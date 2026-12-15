//! Waiting for a tick of a shard to be committed.

use std::sync::PoisonError;
use std::time::Instant;

use crate::commands::replica::main_thread::replica_run::ReplicaRun;
use crate::commands::replica::shared::State;
use crate::commands::replica::timing::{self, PULL_EVERY, REPORT_EVERY, STALE_AFTER, WAIT};
use crate::domain::vote::Vote;
use crate::platform::error;
use crate::platform::hash;

/// How a wait for a committed tick ended.
pub(super) enum Awaited {
    Committed(Box<Vote>),
    /// The replica's shard went on without it: what it waits for won't come.
    Behind,
    /// The votes for the tick of the replica's own shard can't give a quorum: the tick is
    /// computed again, as this attempt.
    Again(u32),
}

impl ReplicaRun<'_> {
    /// Waits until tick `tick` of shard `shard` is committed.
    pub(super) fn await_commit(&mut self, shard: u32, tick: u64) -> error::Result<Awaited> {
        let own = self.shared().own.shard;
        let rule = self.shared().rule(shard, tick);
        let (quorum, size) = (rule.quorum, rule.size);
        let started = Instant::now();
        let mut pulled = Instant::now();
        let mut reported = Instant::now();
        let mut pulls = 0u32;
        loop {
            self.check()?;
            if let Some(vote) = self.client.committed(shard, tick)? {
                return Ok(Awaited::Committed(Box::new(vote)));
            }
            let (attempt, possible, behind, votes) = {
                let state = self.shared().state();
                let later = state
                    .tally
                    .last_committed(own, |tick| self.shared().rule(own, tick));
                (
                    state.tally.attempt(shard, tick, rule),
                    state.tally.can_commit(shard, tick, rule),
                    later.is_some_and(|later| later > tick),
                    self.describe_votes(&state, shard, tick),
                )
            };
            if !possible {
                let reason = format!(
                    "tick {tick} of shard {shard} can't be committed: its {size} replica(s) \
                     voted and no {quorum} of them for the same result{} ({votes})",
                    if rule.retries > 0 {
                        ", also when they computed it again"
                    } else {
                        ""
                    }
                );
                return Err(self.fail(&reason));
            }
            // No quorum can come of the votes for this replica's result: its shard computes
            // the tick again.
            if shard == own && self.voted == Some(tick) && attempt > self.attempt {
                return Ok(Awaited::Again(attempt));
            }
            if behind && started.elapsed() > STALE_AFTER {
                return Ok(Awaited::Behind);
            }
            if self.is_stopping() && started.elapsed() > timing::give_up_after() {
                return Err(self.stopped(&format!(
                    "the run is stopping and tick {tick} of shard {shard} has no quorum ({votes})"
                )));
            }
            self.housekeeping()?;
            if pulled.elapsed() > PULL_EVERY {
                pulls += 1;
                self.client.pull_votes(shard, tick, pulls.is_multiple_of(4));
                pulled = Instant::now();
            }
            if reported.elapsed() > REPORT_EVERY {
                eprintln!(
                    "waiting for {quorum} equal vote(s) for tick {tick} of shard {shard}: {votes}"
                );
                reported = Instant::now();
            }
            let state = self.shared().state();
            drop(
                self.shared()
                    .changed
                    .wait_timeout(state, WAIT)
                    .unwrap_or_else(PoisonError::into_inner),
            );
        }
    }

    fn describe_votes(&self, state: &State, shard: u32, tick: u64) -> String {
        let manifest = self.shared().manifest();
        let votes: Vec<String> = state
            .tally
            .votes(shard, tick)
            .iter()
            .map(|vote| {
                let name = manifest
                    .replica_with(&vote.replica)
                    .map_or("?", |replica| replica.name.as_str());
                let again = if vote.attempt > 0 {
                    format!(" (computed again, {})", vote.attempt)
                } else {
                    String::new()
                };
                format!("{name} {}{again}", &hash::hex(&vote.digest)[..12])
            })
            .collect();
        if votes.is_empty() {
            "no votes yet".to_string()
        } else {
            votes.join(", ")
        }
    }

    /// Whether tick `tick` of this replica's shard is committed by votes of others.
    pub(super) fn committed_elsewhere(&self, tick: u64) -> error::Result<bool> {
        Ok(self
            .client
            .committed(self.shared().own.shard, tick)?
            .is_some())
    }
}
