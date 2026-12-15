//! One tick, from wherever the replica is to the end of a barrier.

use crate::commands::replica::main_thread::commit::Awaited;
use crate::commands::replica::main_thread::replica_run::ReplicaRun;
use crate::domain::events;
use crate::platform::error;

impl ReplicaRun<'_> {
    /// Whether this replica is still rejoining at tick `tick`: the replicas of the run had
    /// completed the tick when it joined them, or committed it while it computed the ticks
    /// before. It computes such ticks itself. Once it has caught up, a tick committed before
    /// it got there is taken from its group instead (see `compute`): it is only slower.
    fn is_behind(&mut self, tick: u64) -> error::Result<bool> {
        if self.frontier <= tick {
            self.rejoining = self.rejoining && self.committed_elsewhere(tick)?;
        }
        Ok(self.rejoining)
    }

    /// Whether the committed votes for tick `tick` of every shard can still be had: asks for
    /// those not held. With them a replica that is behind computes the tick itself, and takes
    /// what the other shards sent in it as at any barrier.
    fn log_reaches(&mut self, tick: u64) -> error::Result<bool> {
        for shard in 0..self.shared().manifest().shards() {
            if self.client.committed(shard, tick)?.is_none() {
                self.client.pull_votes(shard, tick, true);
            }
            if self.client.committed(shard, tick)?.is_none() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether a replica of this replica's group holds the committed result of tick `tick`, or
    /// of a later one, to take. Asking makes them keep their next committed result.
    pub(super) fn result_to_take(&mut self, tick: u64) -> error::Result<bool> {
        Ok(!self.client.held_results(tick)?.is_empty())
    }

    /// One tick, from wherever this replica is to the end of a barrier.
    pub(super) fn tick(&mut self) -> error::Result<()> {
        let own = self.shared().own.shard;
        let mut tick = self.processor.tick();
        self.attempt = 0;
        self.voted = None;
        // A tick the others completed is computed here from the log, when the log reaches
        // back to it. A tick that was only committed while this replica was on its way to it
        // is not, when its result is there to take.
        let behind = self.is_behind(tick)?;
        // Catching up says nothing of how fast this replica is: such ticks aren't judged.
        self.balance.away = behind;
        let replaying = behind && self.log_reaches(tick)?;
        if replaying && !self.replaying {
            let text = format!("behind the others: computing the ticks from {tick} from the log");
            self.shared().tell(events::Kind::Warning, &text);
        }
        self.replaying = replaying;
        let mut computes = self.replaying || (!behind && !self.committed_elsewhere(tick)?);
        // A replica of the group keeps a result only when asked before its next tick is
        // committed: when none holds this one, the group may be waiting for this replica's vote
        // on a later tick, and only computing this one from the log gets the run any further.
        if !computes && !behind && !self.result_to_take(tick)? && self.log_reaches(tick)? {
            let text = format!(
                "behind the others, and no replica of the group holds the result of tick \
                 {tick}: computing it from the log"
            );
            self.shared().note(events::Kind::Warning, &text);
            self.replaying = true;
            computes = true;
        }
        // Behind and out of the log's reach: nothing to compute, a result to take.
        let mut in_place = computes && self.compute(tick)?;
        while in_place {
            self.set_phase("waiting for a quorum");
            match self.await_commit(own, tick)? {
                Awaited::Committed(vote) => {
                    let mine = self.own_digest;
                    if mine != Some(vote.digest) {
                        self.shared().tell(events::Kind::Warning, &format!(
                            "WARNING: this replica's result of tick {tick} is not the committed \
                             one: taking the committed result from its group"
                        ));
                        in_place = false;
                    }
                    break;
                }
                Awaited::Behind => in_place = false,
                Awaited::Again(attempt) => in_place = self.compute_again(tick, attempt)?,
            }
        }
        loop {
            if !in_place {
                self.replaying = false;
                self.rejoining = false;
                tick = self.catch_up(tick)?;
            }
            if self.barrier(tick)? {
                return Ok(());
            }
            // What this tick needed is gone: only a later result helps.
            tick += 1;
            in_place = false;
        }
    }
}
