//! `Shared`: what every thread of a replica holds a reference to.

use std::env;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::Instant;

use crate::commands::replica::hooks::UNREACHABLE;
use crate::commands::replica::shared::members::Members;
use crate::commands::replica::shared::state::State;
use crate::domain::format::Shape;
use crate::domain::manifest::{Manifest, Replica};
use crate::domain::vote::{Rule, Vote};
use crate::platform::link::{Answer, Link, Question};

/// What every thread of a replica knows.
pub struct Shared {
    state: Mutex<State>,
    pub changed: Condvar,
    /// Who takes part in the run, and the link to them. Both are replaced together when the
    /// run goes on with another manifest (`ReplicaRun::change_manifest`).
    pub members: RwLock<Arc<Members>>,
    pub own: Replica,
    pub shape: Shape,
    /// The hash of the signals this replica reads from outside (`--input`), if any: every
    /// replica of a run must read the same.
    pub inputs: Option<String>,
    /// Replicas this one can't reach directly (the `UNREACHABLE` test hook).
    cut: Vec<String>,
}

impl Shared {
    pub fn new(
        manifest: Manifest,
        previous: Option<Manifest>,
        link: Link,
        own: Replica,
        shape: Shape,
        completed: u64,
    ) -> Shared {
        let previous = previous.map(Arc::new);
        Shared {
            state: Mutex::new(State {
                completed,
                phase: "starting",
                ..State::default()
            }),
            changed: Condvar::new(),
            members: RwLock::new(Arc::new(Members::new(manifest, link, previous))),
            own,
            shape,
            inputs: None,
            cut: env::var(UNREACHABLE)
                .map(|names| names.split(',').map(str::to_string).collect())
                .unwrap_or_default(),
        }
    }

    /// Asks `peer` over a connection to it (`body` makes it a `POST`).
    pub fn direct(&self, peer: &str, url: &str, body: Option<&[u8]>) -> Result<Answer, String> {
        if self.cut.iter().any(|name| name == peer) {
            return Err(format!("{peer} can't be reached from here (test hook)"));
        }
        let members = self.members();
        match body {
            Some(body) => members.link.send(peer, url, body),
            None => members.link.ask(peer, url),
        }
    }

    pub fn members(&self) -> Arc<Members> {
        Arc::clone(&self.members.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// The manifest the run goes by now.
    pub fn manifest(&self) -> Arc<Manifest> {
        Arc::clone(&self.members().manifest)
    }

    /// How tick `tick` of `shard` is committed: by the manifest that holds for that tick.
    pub fn rule(&self, shard: u32, tick: u64) -> Rule {
        self.members().manifest_at(tick).rule(shard)
    }

    pub fn manifest_hash(&self) -> String {
        self.members().hash.clone()
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        // A panic while holding the lock leaves nothing half-changed that the others act on:
        // every change is a single insert or assignment.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes in the votes in `bytes`. Votes that aren't genuine, or of a replica that may not
    /// vote for the shard they name, are left out.
    pub fn take_votes(&self, bytes: &[u8]) {
        let Some(votes) = Vote::decode_all(bytes) else {
            return;
        };
        let members = self.members();
        let mut state = self.state();
        let oldest = state.completed.saturating_sub(members.manifest.log);
        for vote in votes {
            // Who may vote for a tick is the manifest's that holds for it.
            let manifest = members.manifest_at(vote.tick);
            let allowed = manifest
                .replica_with(&vote.replica)
                .is_some_and(|replica| replica.shard == vote.shard)
                && vote.components.batches.len() == manifest.shards() as usize
                && vote.tick >= oldest
                && vote.attempt <= manifest.retries
                && vote.is_genuine(manifest.network);
            if allowed {
                self.count(&mut state, vote);
            }
        }
        drop(state);
        self.changed.notify_all();
    }

    /// Counts `vote`, a genuine vote of a replica that may vote for its shard: the one way a
    /// vote enters the tally. It also notes when the vote came, and when the tick of its shard
    /// was first found committed, which the balance of the run is measured from (`Seen`).
    pub fn count(&self, state: &mut State, vote: Vote) {
        let now = Instant::now();
        let (shard, tick) = (vote.shard, vote.tick);
        // A tick computed again is measured by nobody: only its first votes have a moment.
        if vote.attempt == 0 {
            state.seen.vote(tick, &vote.replica, vote.digest, now);
        }
        let new = match state.tally.add(vote) {
            Ok(new) => new,
            Err(evidence) => {
                state.evidence.get_or_insert(evidence);
                false
            }
        };
        if new && state.seen.awaits_commit(tick, shard) {
            let committed = state.tally.committed(shard, tick, self.rule(shard, tick));
            if matches!(committed, Ok(Some(_))) {
                state.seen.commit(tick, shard, now);
            }
        }
    }

    pub fn name_of(&self, question: &Question) -> String {
        let manifest = self.manifest();
        question
            .from
            .and_then(|key| manifest.replica_with(&key))
            .map_or_else(|| "?".to_string(), |replica| replica.name.clone())
    }
}
