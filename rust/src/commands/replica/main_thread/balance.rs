//! The balance of the run as this replica measures it: the moments of every tick it computes in
//! step with the run become a sample, `domain::balance` judges the last of them at the end of
//! each barrier, and what it finds is told as a warning. It only reads the clock: nothing here
//! changes a tick, a vote or what a replica waits for.

use std::time::Instant;

use crate::commands::replica::main_thread::replica_run::ReplicaRun;
use crate::commands::replica::shared::State;
use crate::domain::balance::{self, Place, Sample, Told, Window};
use crate::domain::events;
use crate::domain::manifest::{Manifest, Replica};
use crate::platform::hash::Hash;
use crate::platform::identity::PublicKey;

/// What a replica keeps to judge the balance of its run.
pub struct Balance {
    window: Window,
    told: Told,
    /// The tick this replica computes as its first attempt and not from the log, while it does.
    begun: Option<u64>,
    /// The tick after the last one it so computed to the end, and when that tick could begin:
    /// the moment the one before was committed for every shard here. A tick's times are counted
    /// from then, so a replica's barrier is part of its tick as it is of everyone's.
    origin: Option<(u64, Instant)>,
    /// The tick whose barrier this run ended last.
    last: Option<u64>,
    /// Whether the tick under way is one the run had completed while this replica was away: it
    /// catches up, which says nothing of how fast it is.
    pub(super) away: bool,
}

impl Balance {
    /// Nothing measured yet, to be judged from the last `window` ticks.
    #[must_use]
    pub fn new(window: usize) -> Balance {
        Balance {
            window: Window::new(window),
            told: Told::default(),
            begun: None,
            origin: None,
            last: None,
            away: false,
        }
    }

    /// Forgets what was measured and told: the run goes on with other replicas or quorums, and
    /// the ticks before say nothing of it.
    pub(super) fn start_over(&mut self) {
        self.window.clear();
        self.told = Told::default();
        self.origin = None;
    }
}

/// The moments of a tick as the state holds them at the end of its barrier.
struct Moments {
    /// When the vote of each replica for the committed result of its shard was first held, by
    /// the replica's place in `Manifest::replicas`.
    votes: Vec<Option<Instant>>,
    /// When the tick of each shard was first found committed.
    commits: Vec<Option<Instant>>,
}

impl Moments {
    /// Those of tick `tick`, whose replicas and quorums are `manifest`'s.
    fn read(state: &State, manifest: &Manifest, tick: u64) -> Moments {
        let digest = |shard: u32| -> Option<Hash> {
            let committed = state.tally.committed(shard, tick, manifest.rule(shard));
            committed.ok().flatten().map(|vote| vote.digest)
        };
        let digests: Vec<Option<Hash>> = (0..manifest.shards()).map(digest).collect();
        let vote = |shard: u32, key| {
            let digest = digests.get(shard as usize).copied().flatten()?;
            state.seen.vote_at(tick, key, &digest)
        };
        let replicas = manifest.replicas.iter();
        Moments {
            votes: replicas
                .map(|replica| vote(replica.shard, &replica.key))
                .collect(),
            commits: (0..manifest.shards())
                .map(|shard| state.seen.commit_at(tick, shard))
                .collect(),
        }
    }

    /// When the tick was committed for every shard: when the next one could begin.
    fn ready(&self) -> Option<Instant> {
        let all: Option<Vec<Instant>> = self.commits.iter().copied().collect();
        all.and_then(|all| all.into_iter().max())
    }
}

/// Whether findings are told only when they are news, or all that hold.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Telling {
    News,
    All,
}

fn replica_is(replica: &Replica, key: &PublicKey) -> bool {
    replica.key == *key
}

/// Whether a shard's tick was committed without a replica: `commit`, when it was committed,
/// came before `vote`, when the replica's vote for that result was held, or there is no such
/// vote.
fn without(vote: Option<Instant>, commit: Option<Instant>) -> bool {
    match (vote, commit) {
        (Some(vote), Some(commit)) => commit < vote,
        _ => true,
    }
}

/// The sample of a tick from its `moments`, for the replica at `own` in the manifest's
/// replicas, in microseconds since `origin`, the moment the tick could begin; what came before
/// it counts as 0. `None` when the replica has no vote for the committed result, or a shard no
/// moment it was committed at.
fn sample_of(moments: &Moments, origin: Instant, own: usize) -> Option<Sample> {
    let since = |at: Instant| {
        let micros = at.saturating_duration_since(origin).as_micros();
        u64::try_from(micros).unwrap_or(u64::MAX)
    };
    let committed: Option<Vec<u64>> = moments.commits.iter().map(|at| at.map(since)).collect();
    Some(Sample {
        voted: since(moments.votes.get(own).copied().flatten()?),
        votes: moments.votes.iter().map(|at| at.map(since)).collect(),
        committed: committed?,
    })
}

impl ReplicaRun<'_> {
    /// Tick `tick` is about to be computed: in step with the run when it is this replica's
    /// first attempt and not a tick it computes from the log.
    pub(super) fn balance_begin(&mut self, tick: u64) {
        self.balance.begun = (self.attempt == 0 && !self.replaying).then_some(tick);
    }

    /// The tick under way is not in step with the run any more: its work was dropped for a
    /// result to take, or it is finished as from the log.
    pub(super) fn balance_out_of_step(&mut self) {
        self.balance.begun = None;
    }

    /// The barrier of tick `tick` ended here: takes the tick's sample when it was computed in
    /// step, notes whether the shard committed it without this replica, and tells what the
    /// last ticks show that is news. The moments of the tick are forgotten.
    pub(super) fn balance_end(&mut self, tick: u64) {
        let shared = self.client.shared;
        let in_place = self.balance.begun.take() == Some(tick);
        let origin = self.balance.origin.take().filter(|(of, _)| *of == tick);
        let last = self.balance.last.replace(tick);
        let members = shared.members();
        let manifest = members.manifest_at(tick);
        let moments = {
            let mut state = shared.state();
            let moments = Moments::read(&state, manifest, tick);
            state.seen.forget_through(tick);
            moments
        };
        if in_place {
            self.balance.origin = moments.ready().map(|at| (tick + 1, at));
        }
        // A tick from before the network file that lists this replica is not its to judge.
        let own = |replica: &Replica| replica_is(replica, &shared.own.key);
        let Some(own) = manifest.replicas.iter().position(own) else {
            return;
        };
        if self.balance.away {
            return;
        }
        // The ticks between the last barrier and this one were taken with a result: the shard
        // committed them without this replica.
        let skipped = last.map_or(0, |last| tick.saturating_sub(last + 1));
        for _ in 0..skipped.min(self.balance.window.size() as u64) {
            self.balance.window.note_tick(true);
        }
        let shard = shared.own.shard as usize;
        let commit = moments.commits.get(shard).copied().flatten();
        self.balance
            .window
            .note_tick(without(moments.votes[own], commit));
        if let Some((_, origin)) = origin.filter(|_| in_place)
            && let Some(sample) = sample_of(&moments, origin, own)
        {
            self.balance.window.add(sample);
        }
        self.tell_balance(manifest, own, Telling::News);
    }

    /// Tells what holds of the balance when the run ends, told before or not.
    pub fn balance_summary(&mut self) {
        let shared = self.client.shared;
        let manifest = shared.manifest();
        let own = |replica: &Replica| replica_is(replica, &shared.own.key);
        if let Some(own) = manifest.replicas.iter().position(own) {
            self.tell_balance(&manifest, own, Telling::All);
        }
    }

    /// Judges the last ticks for this replica, the one at `own` in `manifest`'s replicas, and
    /// tells what it finds. Never called with the state's lock held.
    fn tell_balance(&mut self, manifest: &Manifest, own: usize, telling: Telling) {
        let shared = self.client.shared;
        let shard_of: Vec<u32> = manifest.replicas.iter().map(|peer| peer.shard).collect();
        let ranges = manifest.ranges().iter();
        let neurons: Vec<u64> = ranges.map(|range| range.end - range.start).collect();
        let place = Place {
            shard: shared.own.shard,
            replica: own,
            shard_of: &shard_of,
            neurons: &neurons,
        };
        let window = self.balance.window.size();
        for finding in balance::findings(&self.balance.window, &place) {
            let news = self.balance.told.is_news(&finding, &place);
            if news || telling == Telling::All {
                let text = balance::describe(&finding, &place, &shared.own.name, window);
                shared.tell(events::Kind::Warning, &format!("WARNING: {text}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_sample_counts_from_the_moment_the_tick_could_begin() {
        let origin = Instant::now();
        let at = |ms: u64| Some(origin + Duration::from_millis(ms));
        let moments = Moments {
            votes: vec![at(40), None, at(90)],
            commits: vec![at(40), at(95)],
        };
        assert_eq!(moments.ready(), at(95));
        assert_eq!(
            sample_of(&moments, origin, 0),
            Some(Sample {
                voted: 40_000,
                votes: vec![Some(40_000), None, Some(90_000)],
                committed: vec![40_000, 95_000],
            })
        );
        // What came before the tick could begin came at its start: no time is negative.
        let late = origin + Duration::from_millis(60);
        let sample = sample_of(&moments, late, 2).expect("a sample");
        assert_eq!((sample.voted, sample.committed[0]), (30_000, 0));
        assert_eq!(sample.votes[0], Some(0));
        // No sample without this replica's own vote for the committed result, or while a shard
        // has no moment it was committed at.
        assert_eq!(sample_of(&moments, origin, 1), None);
        let open = Moments {
            votes: vec![at(40)],
            commits: vec![at(40), None],
        };
        assert_eq!(sample_of(&open, origin, 0), None);
        assert_eq!(open.ready(), None);
    }

    #[test]
    fn a_tick_is_committed_without_a_replica_that_voted_later_or_not_for_it() {
        let now = Instant::now();
        let later = now + Duration::from_micros(1);
        // Its own vote made the quorum, or came before it.
        assert!(!without(Some(now), Some(now)));
        assert!(!without(Some(now), Some(later)));
        assert!(without(Some(later), Some(now)));
        // It voted for another result, or not at all: the committed one is the group's.
        assert!(without(None, Some(now)));
        assert!(without(None, None));
    }
}
