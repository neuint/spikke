//! The commit rule: the votes of each tick, the quorum that commits one, and the evidence
//! of a replica that voted twice or of two groups that both reached the quorum.

use std::collections::BTreeMap;

use crate::domain::vote::signed::Vote;
use crate::platform::hash::{self, Hash};

/// Proof that replicas did what an honest one never does. Both sets of votes are signed, so
/// anyone can check it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Evidence {
    /// One replica signed two different results for one computation of a tick.
    TwoVotes(Box<Vote>, Box<Vote>),
    /// Two different results of one tick each have a quorum of votes: as many replicas as a
    /// quorum lied together.
    TwoQuorums(Vec<Vote>, Vec<Vote>),
}

impl Evidence {
    /// What happened, with the votes that prove it as hex.
    #[must_use]
    pub fn describe(&self) -> String {
        let hex = |votes: &[&Vote]| {
            let list: Vec<String> = votes.iter().map(|v| hash::hex(&v.encode())).collect();
            list.join("\n  ")
        };
        match self {
            Evidence::TwoVotes(first, second) => format!(
                "replica {} signed two results for tick {} of shard {}; the votes:\n  {}",
                first.replica,
                first.tick,
                first.shard,
                hex(&[first, second])
            ),
            Evidence::TwoQuorums(first, second) => {
                let all: Vec<&Vote> = first.iter().chain(second).collect();
                format!(
                    "tick {} of shard {} has two different results with a quorum each ({} and \
                     {} votes); the votes:\n  {}",
                    first[0].tick,
                    first[0].shard,
                    first.len(),
                    second.len(),
                    hex(&all)
                )
            }
        }
    }
}

/// How the ticks of one shard are committed: `quorum` equal votes of its `size` replicas, and
/// up to `retries` more computations of a tick whose votes can't give a quorum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    pub quorum: usize,
    pub size: usize,
    pub retries: u32,
}

/// The votes a replica holds, by tick and shard.
///
/// A replica votes once for each computation (attempt) of a tick. Attempt 0 counts first.
/// When its votes can't give a quorum any more (the largest group of equal votes, with every
/// replica that hasn't voted, is smaller), the attempt is dead and the next one counts, up to
/// [`Rule::retries`]: every replica of the shard computes the tick again from the state before
/// it. A dead attempt stays dead and a committed one stays committed whatever votes come
/// later, so everyone who holds the same votes finds the same attempt and the same result.
#[derive(Debug, Default)]
pub struct Tally {
    votes: BTreeMap<(u64, u32), Vec<Vote>>,
}

impl Tally {
    /// Takes in a genuine vote of a replica that may vote for its shard (the caller checked
    /// both). Returns whether it is new; a second, different vote of the same replica for the
    /// same attempt of the same tick is evidence against it.
    pub fn add(&mut self, vote: Vote) -> Result<bool, Evidence> {
        let votes = self.votes.entry((vote.tick, vote.shard)).or_default();
        let same = |held: &&Vote| held.replica == vote.replica && held.attempt == vote.attempt;
        if let Some(held) = votes.iter().find(same) {
            if held.digest == vote.digest {
                return Ok(false);
            }
            return Err(Evidence::TwoVotes(Box::new(held.clone()), Box::new(vote)));
        }
        votes.push(vote);
        Ok(true)
    }

    /// The votes held for tick `tick` of shard `shard`, of every attempt.
    #[must_use]
    pub fn votes(&self, shard: u32, tick: u64) -> &[Vote] {
        self.votes.get(&(tick, shard)).map_or(&[], Vec::as_slice)
    }

    /// The votes for attempt `attempt` of tick `tick` of shard `shard`, grouped by digest,
    /// largest group first and equal sizes by digest.
    fn groups(&self, shard: u32, tick: u64, attempt: u32) -> Vec<Vec<&Vote>> {
        let mut by_digest: BTreeMap<Hash, Vec<&Vote>> = BTreeMap::new();
        for vote in self.votes(shard, tick) {
            if vote.attempt == attempt {
                by_digest.entry(vote.digest).or_default().push(vote);
            }
        }
        let mut groups: Vec<Vec<&Vote>> = by_digest.into_values().collect();
        groups.sort_by_key(|group| usize::MAX - group.len());
        groups
    }

    /// Whether attempt `attempt` can still give a quorum.
    fn is_open(&self, shard: u32, tick: u64, attempt: u32, rule: Rule) -> bool {
        let groups = self.groups(shard, tick, attempt);
        let voted: usize = groups.iter().map(Vec::len).sum();
        let largest = groups.first().map_or(0, Vec::len);
        largest + rule.size.saturating_sub(voted) >= rule.quorum
    }

    /// The attempt of tick `tick` of shard `shard` that counts: the first that isn't dead.
    /// One past [`Rule::retries`] when all of them are.
    #[must_use]
    pub fn attempt(&self, shard: u32, tick: u64, rule: Rule) -> u32 {
        (0..=rule.retries)
            .find(|&attempt| self.is_open(shard, tick, attempt, rule))
            .unwrap_or(rule.retries + 1)
    }

    /// The committed result of tick `tick` of shard `shard`, if a quorum of equal votes is held
    /// for the attempt that counts: one of those votes. Two results with a quorum each are
    /// evidence.
    pub fn committed(&self, shard: u32, tick: u64, rule: Rule) -> Result<Option<&Vote>, Evidence> {
        let groups = self.groups(shard, tick, self.attempt(shard, tick, rule));
        match groups.as_slice() {
            [first, second, ..] if second.len() >= rule.quorum => Err(Evidence::TwoQuorums(
                first.iter().map(|&vote| vote.clone()).collect(),
                second.iter().map(|&vote| vote.clone()).collect(),
            )),
            [first, ..] if first.len() >= rule.quorum => Ok(Some(first[0])),
            _ => Ok(None),
        }
    }

    /// Whether tick `tick` of shard `shard` can still be committed: an attempt is left that
    /// isn't dead.
    #[must_use]
    pub fn can_commit(&self, shard: u32, tick: u64, rule: Rule) -> bool {
        self.attempt(shard, tick, rule) <= rule.retries
    }

    /// The last tick of shard `shard` that is committed by the votes held; `rule` gives the
    /// rule of a tick, which changes when a run goes on with another manifest.
    #[must_use]
    pub fn last_committed(&self, shard: u32, rule: impl Fn(u64) -> Rule) -> Option<u64> {
        self.votes
            .keys()
            .rev()
            .filter(|(_, of)| *of == shard)
            .map(|(tick, _)| *tick)
            .find(|&tick| matches!(self.committed(shard, tick, rule(tick)), Ok(Some(_))))
    }

    /// Forgets the votes of ticks before `tick`.
    pub fn forget_before(&mut self, tick: u64) {
        self.votes = self.votes.split_off(&(tick, 0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::vote::testing;

    fn rule(quorum: usize, size: usize) -> Rule {
        Rule {
            quorum,
            size,
            retries: 0,
        }
    }

    #[test]
    fn a_tick_commits_with_a_quorum_of_equal_votes() {
        let (_dir, keys) = testing::identities(3);
        let mut tally = Tally::default();
        assert_eq!(tally.committed(0, 5, rule(1, 9)), Ok(None));
        assert_eq!(tally.add(testing::vote(&keys[0], 5, 1)), Ok(true));
        assert_eq!(tally.add(testing::vote(&keys[0], 5, 1)), Ok(false));
        // First wins with a quorum of 1; with 2 the tick waits for a second equal vote.
        assert!(tally.committed(0, 5, rule(1, 9)).unwrap().is_some());
        assert_eq!(tally.committed(0, 5, rule(2, 9)), Ok(None));
        assert_eq!(tally.add(testing::vote(&keys[1], 5, 9)), Ok(true));
        assert_eq!(tally.committed(0, 5, rule(2, 9)), Ok(None));
        assert!(tally.can_commit(0, 5, rule(2, 3)));
        assert!(!tally.can_commit(0, 5, rule(2, 2)));
        assert!(!tally.can_commit(0, 5, rule(3, 3)));
        assert_eq!(tally.add(testing::vote(&keys[2], 5, 1)), Ok(true));
        let committed = tally
            .committed(0, 5, rule(2, 9))
            .unwrap()
            .expect("committed");
        assert_eq!(committed.digest, testing::vote(&keys[0], 5, 1).digest);
        assert_eq!(tally.votes(0, 5).len(), 3);
        assert_eq!(tally.votes(1, 5).len(), 0);
        assert!(tally.can_commit(0, 6, rule(3, 3)));
    }

    #[test]
    fn the_last_committed_tick_and_forgetting() {
        let (_dir, keys) = testing::identities(2);
        let mut tally = Tally::default();
        for tick in 3..6 {
            tally.add(testing::vote(&keys[0], tick, 1)).unwrap();
        }
        tally.add(testing::vote(&keys[1], 4, 1)).unwrap();
        assert_eq!(tally.last_committed(0, |_| rule(1, 9)), Some(5));
        assert_eq!(tally.last_committed(0, |_| rule(2, 9)), Some(4));
        assert_eq!(tally.last_committed(1, |_| rule(1, 9)), None);
        tally.forget_before(5);
        assert_eq!(tally.last_committed(0, |_| rule(2, 9)), None);
        assert_eq!(tally.votes(0, 5).len(), 1);
        assert!(tally.votes(0, 4).is_empty());
    }

    #[test]
    fn two_votes_of_one_replica_are_evidence() {
        let (_dir, keys) = testing::identities(1);
        let mut tally = Tally::default();
        tally.add(testing::vote(&keys[0], 5, 1)).unwrap();
        let evidence = tally.add(testing::vote(&keys[0], 5, 2)).unwrap_err();
        assert!(matches!(&evidence, Evidence::TwoVotes(a, b) if a.digest != b.digest));
        assert!(
            evidence
                .describe()
                .contains("signed two results for tick 5")
        );
        // The first vote stays the replica's vote.
        assert_eq!(tally.votes(0, 5).len(), 1);
    }

    #[test]
    fn two_quorums_for_one_tick_are_evidence() {
        let (_dir, keys) = testing::identities(4);
        let mut tally = Tally::default();
        for (k, key) in keys.iter().enumerate() {
            tally.add(testing::vote(key, 5, 1 + (k as u8 % 2))).unwrap();
        }
        let evidence = tally.committed(0, 5, rule(2, 9)).unwrap_err();
        assert!(matches!(&evidence, Evidence::TwoQuorums(a, b) if a.len() == 2 && b.len() == 2));
        assert!(evidence.describe().contains("two different results"));
        // A quorum of 3 was never reached by either.
        assert_eq!(tally.committed(0, 5, rule(3, 9)), Ok(None));
    }

    #[test]
    fn a_tick_without_a_quorum_is_computed_again() {
        let (_dir, keys) = testing::identities(3);
        let once = rule(2, 3);
        let again = Rule { retries: 1, ..once };
        let mut tally = Tally::default();
        // Two votes that differ leave attempt 0 open while the third replica hasn't voted.
        tally.add(testing::vote(&keys[0], 5, 1)).unwrap();
        tally.add(testing::vote(&keys[1], 5, 2)).unwrap();
        assert_eq!(tally.attempt(0, 5, again), 0);
        // A vote for the next attempt doesn't count before this one is dead.
        tally.add(testing::vote_in(&keys[0], 5, 1, 4)).unwrap();
        assert_eq!(tally.committed(0, 5, again), Ok(None));
        tally.add(testing::vote(&keys[2], 5, 3)).unwrap();
        assert_eq!(tally.attempt(0, 5, again), 1);
        assert!(tally.can_commit(0, 5, again));
        assert!(
            !tally.can_commit(0, 5, once),
            "without retries the tick is lost"
        );
        assert_eq!(tally.committed(0, 5, again), Ok(None));
        // The second vote of a replica is no evidence when it is of another attempt.
        tally.add(testing::vote_in(&keys[1], 5, 1, 4)).unwrap();
        let committed = tally.committed(0, 5, again).unwrap().expect("committed");
        assert_eq!(
            (committed.attempt, committed.digest),
            (1, testing::vote(&keys[0], 5, 4).digest)
        );
        assert_eq!(tally.last_committed(0, |_| again), Some(5));
        // Two different votes for one attempt still are.
        let evidence = tally.add(testing::vote_in(&keys[1], 5, 1, 6)).unwrap_err();
        assert!(matches!(evidence, Evidence::TwoVotes(..)));
        // An attempt that is dead too ends it.
        let mut tally = Tally::default();
        for attempt in 0..2 {
            for (key, seed) in keys.iter().zip(1u8..) {
                tally
                    .add(testing::vote_in(key, 6, attempt, seed + 3 * attempt as u8))
                    .unwrap();
            }
        }
        assert_eq!(tally.attempt(0, 6, again), 2);
        assert!(!tally.can_commit(0, 6, again));
        assert_eq!(tally.committed(0, 6, again), Ok(None));
    }
}
