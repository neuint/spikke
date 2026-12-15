//! `Seen`: when the votes of a tick first reached this replica, and when the tick of each shard
//! was first found committed here. What the balance of the run is measured from
//! (`main_thread/balance.rs`): nothing else reads it, and it decides nothing about a tick.

use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

use crate::platform::hash::Hash;
use crate::platform::identity::PublicKey;

/// The moments of one tick.
#[derive(Default)]
struct Moments {
    /// By voter: when its first vote was held, and the digest that vote was for.
    votes: HashMap<PublicKey, (Instant, Hash)>,
    /// By shard: when its tick was first found committed.
    commits: HashMap<u32, Instant>,
}

/// When votes came and ticks were committed, as this replica saw them, for the ticks it has
/// not ended yet.
#[derive(Default)]
pub struct Seen {
    ticks: BTreeMap<u64, Moments>,
    /// The last tick forgotten: the moments of it and of those before are not taken any more.
    through: Option<u64>,
}

impl Seen {
    /// Whether the moments of tick `tick` are still taken.
    fn takes(&self, tick: u64) -> bool {
        self.through.is_none_or(|through| tick > through)
    }

    /// Notes that a vote of `replica` for tick `tick`, for the result `digest`, is held from
    /// `now` on. Only its first vote for the tick counts.
    pub fn vote(&mut self, tick: u64, replica: &PublicKey, digest: Hash, now: Instant) {
        if self.takes(tick) {
            let moments = self.ticks.entry(tick).or_default();
            moments.votes.entry(*replica).or_insert((now, digest));
        }
    }

    /// Notes that tick `tick` of shard `shard` was found committed at `now`, if it was not
    /// before.
    pub fn commit(&mut self, tick: u64, shard: u32, now: Instant) {
        if self.takes(tick) {
            let moments = self.ticks.entry(tick).or_default();
            moments.commits.entry(shard).or_insert(now);
        }
    }

    /// Whether the moment tick `tick` of shard `shard` is committed is still to be noted.
    #[must_use]
    pub fn awaits_commit(&self, tick: u64, shard: u32) -> bool {
        self.takes(tick) && self.commit_at(tick, shard).is_none()
    }

    /// When `replica`'s vote for tick `tick` was first held, if that vote was for `digest`.
    #[must_use]
    pub fn vote_at(&self, tick: u64, replica: &PublicKey, digest: &Hash) -> Option<Instant> {
        let (at, voted) = self.ticks.get(&tick)?.votes.get(replica)?;
        (voted == digest).then_some(*at)
    }

    /// When tick `tick` of shard `shard` was first found committed here.
    #[must_use]
    pub fn commit_at(&self, tick: u64, shard: u32) -> Option<Instant> {
        self.ticks.get(&tick)?.commits.get(&shard).copied()
    }

    /// Forgets the moments of tick `tick` and of every tick before it.
    pub fn forget_through(&mut self, tick: u64) {
        if self.takes(tick) {
            self.through = Some(tick);
        }
        let through = self.through.unwrap_or(tick);
        self.ticks.retain(|held, _| *held > through);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::platform::identity::PUBLIC_KEY_BYTES;

    fn key(byte: u8) -> PublicKey {
        PublicKey::from_bytes([byte; PUBLIC_KEY_BYTES])
    }

    #[test]
    fn the_first_moment_of_a_vote_and_of_a_commit_is_kept() {
        let first = Instant::now();
        let later = first + Duration::from_millis(5);
        let mut seen = Seen::default();
        seen.vote(4, &key(1), [7; 32], first);
        seen.vote(4, &key(1), [7; 32], later);
        assert_eq!(seen.vote_at(4, &key(1), &[7; 32]), Some(first));
        // A vote for another result than the committed one is not a vote for it, nor is one
        // that came second.
        assert_eq!(seen.vote_at(4, &key(1), &[8; 32]), None);
        seen.vote(4, &key(1), [8; 32], later);
        assert_eq!(seen.vote_at(4, &key(1), &[8; 32]), None);
        assert_eq!(seen.vote_at(4, &key(2), &[7; 32]), None, "another replica");
        assert_eq!(seen.vote_at(5, &key(1), &[7; 32]), None, "another tick");
        seen.commit(4, 1, first);
        seen.commit(4, 1, later);
        assert_eq!(seen.commit_at(4, 1), Some(first));
        assert!(!seen.awaits_commit(4, 1) && seen.awaits_commit(4, 0));
        assert_eq!(seen.commit_at(4, 0), None, "another shard");
        assert_eq!(seen.commit_at(3, 1), None, "another tick");
    }

    #[test]
    fn the_moments_of_the_ticks_gone_by_are_forgotten_and_not_taken_again() {
        let now = Instant::now();
        let mut seen = Seen::default();
        for tick in [5, 6] {
            seen.vote(tick, &key(1), [7; 32], now);
            seen.commit(tick, 0, now);
        }
        seen.forget_through(5);
        assert_eq!(seen.vote_at(5, &key(1), &[7; 32]), None);
        assert_eq!(seen.commit_at(5, 0), None);
        assert_eq!(seen.vote_at(6, &key(1), &[7; 32]), Some(now));
        assert_eq!(seen.commit_at(6, 0), Some(now));
        // A vote that comes late for a tick gone by is held for nobody: nothing would ever
        // forget it.
        seen.vote(5, &key(2), [7; 32], now);
        seen.commit(4, 0, now);
        assert_eq!(seen.vote_at(5, &key(2), &[7; 32]), None);
        assert_eq!(seen.commit_at(4, 0), None);
        assert!(!seen.awaits_commit(4, 0) && seen.awaits_commit(7, 0));
        // Forgetting less than was forgotten brings nothing back.
        seen.forget_through(2);
        seen.vote(5, &key(2), [7; 32], now);
        assert_eq!(seen.vote_at(5, &key(2), &[7; 32]), None);
    }
}
