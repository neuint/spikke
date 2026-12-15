//! A tick as one replica saw it: when it voted, when the votes of the others reached it, and
//! when the tick of each shard was committed.

/// A tick as one replica saw it. Times are microseconds since the tick could begin: the moment
/// the tick before was committed for every shard, as the replica saw it. A replica's barrier
/// is so part of its tick, as it is of every other replica's.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    /// When it cast its own vote.
    pub voted: u64,
    /// When the vote of each replica for the committed result first reached it, by the
    /// replica's place in `Manifest::replicas`; `None` if it had not when the barrier ended.
    pub votes: Vec<Option<u64>>,
    /// When the tick of each shard was first committed here, by shard.
    pub committed: Vec<u64>,
}

impl Sample {
    /// When the tick of every shard was committed: the latest of `committed`.
    #[must_use]
    pub fn ready(&self) -> u64 {
        self.committed.iter().copied().max().unwrap_or(0)
    }

    /// How long the replica waited for the others after its vote: `ready` less `voted`, and 0
    /// when it voted last.
    #[must_use]
    pub fn waited(&self) -> u64 {
        self.ready().saturating_sub(self.voted)
    }

    /// The shard committed last, the lowest of equals.
    #[must_use]
    pub fn last_shard(&self) -> u32 {
        let ready = self.ready();
        let last = self
            .committed
            .iter()
            .position(|at| *at == ready)
            .unwrap_or(0);
        u32::try_from(last).expect("a network's shards are counted in a u32")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::balance::testing;

    #[test]
    fn a_sample_says_how_long_it_waited_and_for_whom() {
        let early = testing::sample(40, &[40, 90, 70], &[40, 90, 70]);
        assert_eq!(early.ready(), 90_000);
        assert_eq!(early.waited(), 50_000);
        assert_eq!(early.last_shard(), 1);
        // The replica that votes after every shard was committed waited for nobody.
        let late = testing::sample(120, &[40, 90, 120], &[40, 90, 70]);
        assert_eq!(late.waited(), 0);
        // Shards committed at the same moment: the lowest is the last.
        assert_eq!(testing::sample(5, &[5, 5], &[9, 9]).last_shard(), 0);
        // A sample of no shard is no tick of a network: it reads as nothing, and doesn't panic.
        let empty = Sample {
            voted: 3,
            votes: Vec::new(),
            committed: Vec::new(),
        };
        assert_eq!(
            (empty.ready(), empty.waited(), empty.last_shard()),
            (0, 0, 0)
        );
    }
}
