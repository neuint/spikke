//! What the tests of the balance share: runs to judge from, and samples in milliseconds.

use crate::domain::balance::findings::Place;
use crate::domain::balance::sample::Sample;
use crate::domain::balance::window::Window;

/// The replicas and shards of a run, as a `Place` borrows them.
pub(super) struct Run {
    pub(super) shard_of: Vec<u32>,
    pub(super) neurons: Vec<u64>,
}

impl Run {
    /// Where the replica at `replica` of the run's list is.
    pub(super) fn place(&self, replica: usize) -> Place<'_> {
        Place {
            shard: self.shard_of[replica],
            replica,
            shard_of: &self.shard_of,
            neurons: &self.neurons,
        }
    }
}

/// Three shards of 300, 300 and 400 neurons with one replica each.
pub(super) fn one_each() -> Run {
    Run {
        shard_of: vec![0, 1, 2],
        neurons: vec![300, 300, 400],
    }
}

/// Two replicas of shard 0 and one of shard 1, 500 neurons a shard.
pub(super) fn group() -> Run {
    Run {
        shard_of: vec![0, 0, 1],
        neurons: vec![500, 500],
    }
}

/// A sample from times in milliseconds: when the judge voted, when each replica's vote came,
/// when each shard was committed.
pub(super) fn sample(voted: u64, votes: &[u64], committed: &[u64]) -> Sample {
    Sample {
        voted: voted * 1000,
        votes: votes.iter().map(|at| Some(at * 1000)).collect(),
        committed: committed.iter().map(|at| at * 1000).collect(),
    }
}

/// A window of `size` ticks that holds `count` copies of `sample`, none committed without the
/// judge.
pub(super) fn window(size: usize, count: usize, sample: &Sample) -> Window {
    let mut window = Window::new(size);
    for _ in 0..count {
        window.add(sample.clone());
        window.note_tick(false);
    }
    window
}
