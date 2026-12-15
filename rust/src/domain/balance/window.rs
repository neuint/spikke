//! The last ticks a replica measured: the samples of those it computed in step with the run,
//! and for every tick whether its shard committed the tick without it.

use std::collections::VecDeque;

use crate::domain::balance::sample::Sample;

/// How many ticks a replica judges from.
pub const WINDOW: usize = 100;

/// The last `size` samples, and for the last `size` ticks of the run whether the shard's tick
/// was committed before this replica's vote or without it.
pub struct Window {
    size: usize,
    samples: VecDeque<Sample>,
    without: VecDeque<bool>,
}

impl Window {
    /// A window of the last `size` ticks, at least one.
    #[must_use]
    pub fn new(size: usize) -> Window {
        let size = size.max(1);
        Window {
            size,
            samples: VecDeque::with_capacity(size),
            without: VecDeque::new(),
        }
    }

    /// Adds the sample of a tick computed in step with the run, in place of the oldest when
    /// the window is full.
    pub fn add(&mut self, sample: Sample) {
        if self.samples.len() == self.size {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    /// Notes a tick of the run, in step or not: `without` when the shard's tick was committed
    /// before this replica's vote or without it.
    pub fn note_tick(&mut self, without: bool) {
        if self.without.len() == self.size {
            self.without.pop_front();
        }
        self.without.push_back(without);
    }

    /// How many ticks the window holds when it is full.
    #[must_use]
    pub fn size(&self) -> usize {
        self.size
    }

    /// Forgets every tick: what was measured under other replicas or quorums says nothing of
    /// the run as it is now.
    pub fn clear(&mut self) {
        self.samples.clear();
        self.without.clear();
    }

    /// Whether it holds `size` samples: no time is judged from fewer.
    pub(super) fn is_full(&self) -> bool {
        self.samples.len() == self.size
    }

    /// The samples it holds, the oldest first.
    pub(super) fn samples(&self) -> impl Iterator<Item = &Sample> {
        self.samples.iter()
    }

    /// How many of the last `size` ticks of the run were committed without the replica.
    pub(super) fn without(&self) -> usize {
        self.without.iter().filter(|without| **without).count()
    }

    /// How many samples have the measure.
    pub(super) fn having(&self, measure: impl Fn(&Sample) -> Option<u64>) -> usize {
        self.samples.iter().filter_map(measure).count()
    }

    /// The typical value of a measure: its median over the samples that have it, so that a
    /// checkpoint or one slow tick doesn't count. `None` when no sample has it.
    pub(super) fn typical(&self, measure: impl Fn(&Sample) -> Option<u64>) -> Option<u64> {
        let mut values: Vec<u64> = self.samples.iter().filter_map(measure).collect();
        values.sort_unstable();
        values.get(values.len() / 2).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::balance::testing;

    #[test]
    fn a_window_keeps_the_last_ticks_and_their_median() {
        assert_eq!(WINDOW, 100, "the spec judges from the last 100 ticks");
        let mut window = Window::new(3);
        assert_eq!(window.size(), 3);
        assert_eq!(
            window.typical(|sample| Some(sample.voted)),
            None,
            "no sample, no time"
        );
        for voted in [10, 9000, 30] {
            assert!(!window.is_full());
            window.add(testing::sample(voted, &[voted], &[voted]));
        }
        assert!(window.is_full());
        // One slow tick doesn't count: the typical time is the median.
        assert_eq!(window.typical(|sample| Some(sample.voted)), Some(30_000));
        // A fourth sample takes the place of the first.
        window.add(testing::sample(20, &[20], &[20]));
        assert_eq!(window.samples().count(), 3);
        assert_eq!(window.typical(|sample| Some(sample.voted)), Some(30_000));
        assert_eq!(
            window.typical(|sample| Some(sample.voted).filter(|at| *at < 25_000)),
            Some(20_000)
        );
        assert_eq!(
            window.having(|sample| Some(sample.voted).filter(|at| *at < 25_000)),
            1
        );
    }

    #[test]
    fn a_window_counts_the_ticks_committed_without_the_replica() {
        let mut window = Window::new(4);
        for without in [true, true, false, true, false, false] {
            window.note_tick(without);
        }
        // Of the last four ticks, one.
        assert_eq!(window.without(), 1);
        window.add(testing::sample(1, &[1], &[1]));
        window.clear();
        assert_eq!((window.without(), window.samples().count()), (0, 0));
        assert_eq!(window.size(), 4, "a cleared window is as large as before");
        assert_eq!(Window::new(0).size(), 1, "a window holds at least one tick");
    }
}
