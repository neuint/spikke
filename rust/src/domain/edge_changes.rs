//! Which edge records of a file changed since the file was last written: one bit per record, so
//! a write puts only those in the file, adjacent ones together.

use std::iter;
use std::ops::Range;

/// The edge records of a file that changed since it was last written, by their index in the
/// file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdgeChanges {
    bits: Vec<u64>,
    /// Records in the file.
    edges: u64,
}

impl EdgeChanges {
    /// No change yet, for a file of `edges` edge records.
    #[must_use]
    pub fn new(edges: u64) -> EdgeChanges {
        let words = usize::try_from(edges.div_ceil(64)).expect("usize is 64 bits");
        EdgeChanges {
            bits: vec![0; words],
            edges,
        }
    }

    /// Notes that record `edge` changed.
    ///
    /// # Panics
    ///
    /// If the file has no record `edge`.
    pub fn mark(&mut self, edge: u64) {
        assert!(
            edge < self.edges,
            "edge {edge} is outside a file of {} edges",
            self.edges
        );
        let word = usize::try_from(edge / 64).expect("usize is 64 bits");
        self.bits[word] |= 1 << (edge % 64);
    }

    /// Notes that every record changed: the file is to get all of them.
    pub fn mark_all(&mut self) {
        self.bits.fill(u64::MAX);
        // The bits past the last record stay clear, so no run reaches beyond it.
        if let Some(last) = self.bits.last_mut()
            && !self.edges.is_multiple_of(64)
        {
            *last = (1 << (self.edges % 64)) - 1;
        }
    }

    /// The records that changed, adjacent ones in one range, in order.
    #[must_use]
    pub fn runs(&self) -> Vec<Range<u64>> {
        self.runs_in(0..self.edges).collect()
    }

    /// The records of `records` that changed, adjacent ones in one range, in order; a run is cut
    /// at the ends of `records`. Found as they are asked for, so a caller that writes them a
    /// chunk or a run at a time holds no list of the whole file's runs.
    pub fn runs_in(&self, records: Range<u64>) -> impl Iterator<Item = Range<u64>> + '_ {
        let end = records.end.min(self.edges);
        let mut at = records.start;
        iter::from_fn(move || {
            let start = self.next_with(at, end, true);
            if start == end {
                return None;
            }
            at = self.next_with(start, end, false);
            Some(start..at)
        })
    }

    /// The first record of `from..end` whose bit is `changed`, or `end` if there is none.
    fn next_with(&self, from: u64, end: u64, changed: bool) -> u64 {
        let mut at = from;
        while at < end {
            let word = self.bits[usize::try_from(at / 64).expect("usize is 64 bits")];
            let word = if changed { word } else { !word };
            let rest = word >> (at % 64);
            if rest != 0 {
                return (at + u64::from(rest.trailing_zeros())).min(end);
            }
            at = (at / 64 + 1) * 64;
        }
        end
    }

    /// How many records changed.
    #[must_use]
    pub fn count(&self) -> u64 {
        self.bits
            .iter()
            .map(|bits| u64::from(bits.count_ones()))
            .sum()
    }

    /// Forgets every change: the file holds them now.
    pub fn clear(&mut self) {
        self.bits.fill(0);
    }

    /// Whether no record changed.
    #[cfg(test)]
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.bits.iter().all(|&bits| bits == 0)
    }
}

#[cfg(test)]
#[expect(
    clippy::single_range_in_vec_init,
    reason = "a list of one run of records"
)]
mod tests {
    use super::*;

    #[test]
    fn runs_coalesce_adjacent_records() {
        let mut changes = EdgeChanges::new(200);
        assert!(changes.is_clean(), "nothing was marked");
        for edge in [9, 4, 3, 5, 4] {
            changes.mark(edge);
        }
        assert!(!changes.is_clean());
        assert_eq!(changes.runs(), [3..6, 9..10]);
        assert_eq!(changes.count(), 4);
    }

    #[test]
    fn runs_cross_words_and_reach_the_last_record() {
        let mut changes = EdgeChanges::new(130);
        for edge in (60..70).chain([127, 128, 129]) {
            changes.mark(edge);
        }
        changes.mark(0);
        assert_eq!(changes.runs(), [0..1, 60..70, 127..130]);
    }

    #[test]
    fn mark_all_ends_at_the_last_record() {
        for edges in [1, 64, 130] {
            let mut changes = EdgeChanges::new(edges);
            changes.mark_all();
            assert_eq!(changes.runs(), [0..edges]);
        }
        let mut none = EdgeChanges::new(0);
        none.mark_all();
        assert!(none.is_clean() && none.runs().is_empty());
    }

    #[test]
    fn runs_in_a_range_are_cut_at_its_ends() {
        let mut changes = EdgeChanges::new(300);
        for edge in (0..2)
            .chain(5..12)
            .chain(20..21)
            .chain(29..31)
            .chain(60..140)
        {
            changes.mark(edge);
        }
        let runs_in =
            |records: Range<u64>| -> Vec<Range<u64>> { changes.runs_in(records).collect() };
        assert_eq!(runs_in(0..10), [0..2, 5..10]);
        assert_eq!(runs_in(10..20), [10..12]);
        assert_eq!(runs_in(20..30), [20..21, 29..30]);
        assert_eq!(runs_in(30..40), [30..31]);
        assert!(runs_in(40..50).is_empty());
        // Across words, and from and to the middle of one.
        assert_eq!(runs_in(63..129), [63..129]);
        assert_eq!(runs_in(64..128), [64..128]);
        assert_eq!(runs_in(100..300), [100..140]);
        assert_eq!(runs_in(139..141), [139..140]);
        assert!(runs_in(140..300).is_empty());
        assert!(runs_in(7..7).is_empty());
        assert_eq!(runs_in(0..300), changes.runs());
        let mut every = EdgeChanges::new(130);
        every.mark_all();
        assert_eq!(every.runs_in(1..129).collect::<Vec<_>>(), [1..129]);
    }

    #[test]
    fn clear_empties() {
        let mut changes = EdgeChanges::new(100);
        for edge in [0, 63, 64, 99] {
            changes.mark(edge);
        }
        changes.clear();
        assert!(changes.is_clean(), "cleared");
        assert!(changes.runs().is_empty(), "{:?}", changes.runs());
        changes.mark(7);
        assert_eq!(changes.runs(), [7..8]);
    }
}
