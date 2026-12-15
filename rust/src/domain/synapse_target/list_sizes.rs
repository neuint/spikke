//! How many bytes each record's list takes: what a run plans its views and its room from.

use crate::domain::synapse_target::layout::{self, HEADS_START, LINK_BYTES};
use crate::domain::synapse_target::targets::SynapseTargets;

/// How many bytes the list of each record of a file takes in a view ([`SynapseTargets::view`]),
/// as a prefix sum, and the length of its section: what a run plans the GPU's views and the
/// host's room for the lists from (`plan::plan`). Made when a run starts, and dropped once it is
/// planned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListSizes {
    /// The list bytes of the records before each record, and of all of them last: one more than
    /// the records. Empty when the GPU holds no views (`create`).
    before: Vec<u64>,
    /// The length of the section, holes included.
    section: u64,
}

impl From<&SynapseTargets> for ListSizes {
    /// The sizes of the lists `targets` holds.
    fn from(targets: &SynapseTargets) -> ListSizes {
        let entry: u64 = layout::entry_bytes(targets.dimensions);
        let next: u64 = targets.next_offset();
        let mut before: Vec<u64> = Vec::with_capacity(SynapseTargets::index(targets.nodes + 1));
        let mut sum: u64 = 0;
        before.push(sum);
        for record in 0..targets.nodes {
            let mut link: u64 = targets.read_u64(HEADS_START + LINK_BYTES * record);
            while link != 0 {
                sum += entry;
                link = targets.read_u64(link + next);
            }
            before.push(sum);
        }
        ListSizes {
            before,
            section: targets.used_bytes(),
        }
    }
}

impl ListSizes {
    /// No lists and no views: for tests of plans with no lists.
    #[cfg(test)]
    #[must_use]
    pub fn none() -> ListSizes {
        ListSizes::section_only(0)
    }

    /// A section of `section` bytes whose lists the GPU holds no view of.
    #[must_use]
    pub fn section_only(section: u64) -> ListSizes {
        ListSizes {
            before: Vec::new(),
            section,
        }
    }

    /// The sizes of lists of `list_bytes` bytes, record by record, in a section of `section`
    /// bytes: for tests of what is planned from them.
    #[cfg(test)]
    #[must_use]
    pub fn from_list_bytes(list_bytes: &[u64], section: u64) -> ListSizes {
        let mut before: Vec<u64> = vec![0];
        for bytes in list_bytes {
            before.push(before[before.len() - 1] + bytes);
        }
        ListSizes { before, section }
    }

    /// The length of the section, holes included: what the host keeps whole.
    #[must_use]
    pub fn section_bytes(&self) -> u64 {
        self.section
    }

    /// The records these are the sizes of: 0 when there are no views.
    fn records(&self) -> u64 {
        self.before.len().saturating_sub(1) as u64
    }

    /// The bytes the lists of the records `first..first + count` take in a view: their entries.
    /// Records past the file take none: for tests of [`ListSizes::largest_view`].
    #[cfg(test)]
    #[must_use]
    pub fn bytes(&self, first: u64, count: u64) -> u64 {
        let records: u64 = self.records();
        if records == 0 {
            return 0;
        }
        let start: u64 = first.min(records);
        let end: u64 = first.saturating_add(count).min(records);
        let at = |record: u64| self.before[SynapseTargets::index(record)];
        at(end) - at(start)
    }

    /// The length of the view of the records `first..first + count`: its length word, their
    /// heads and their lists: for tests of [`ListSizes::largest_view`].
    #[cfg(test)]
    #[must_use]
    pub fn view_bytes(&self, first: u64, count: u64) -> u64 {
        layout::heads_bytes(count) + self.bytes(first, count)
    }

    /// The largest view a chunk of `chunk_nodes` nodes may have: the heads of that many records,
    /// and the most list bytes that many consecutive records of the file hold, wherever they
    /// start. So it is never less than the view of any chunk the file is cut into, the short last
    /// one too, nor than that of a chunk of fewer nodes: a plan can search for the largest chunk
    /// whose views fit. Chunks past the file are the file. 0 for no chunk, and when there are no
    /// views.
    #[must_use]
    pub fn largest_view(&self, chunk_nodes: u64) -> u64 {
        let records: u64 = self.records();
        let count: u64 = chunk_nodes.min(records);
        if count == 0 {
            return 0;
        }
        let width: usize = SynapseTargets::index(count);
        let most: u64 = self
            .before
            .iter()
            .zip(&self.before[width..])
            .map(|(start, end)| end - start)
            .max()
            .expect("at least one window of records");
        layout::heads_bytes(count) + most
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::synapse_target::testing;

    #[test]
    fn list_sizes_give_the_largest_view() {
        // Lists of 0, 2, 2, 0 and 3 entries of 14 bytes: 0, 28, 28, 0 and 42 bytes.
        let mut targets = SynapseTargets::new(testing::shape());
        for (record, source, index) in [
            (1, 0, 0),
            (1, 2, 1),
            (2, 3, 0),
            (2, 4, 0),
            (4, 1, 0),
            (4, 1, 1),
            (4, 3, 1),
        ] {
            targets.append(record, &testing::pos(source), index);
        }
        let sizes = ListSizes::from(&targets);
        assert_eq!(sizes.section_bytes(), targets.used_bytes());
        assert_eq!(sizes.bytes(0, 5), 98);
        assert_eq!(sizes.bytes(1, 2), 56);
        assert_eq!(sizes.bytes(4, 1), 42);
        assert_eq!(sizes.bytes(3, 0), 0);
        assert_eq!(sizes.view_bytes(1, 3), 8 + 24 + 56);
        for (first, count) in [(0, 5), (1, 3), (4, 1), (2, 0)] {
            assert_eq!(
                sizes.view_bytes(first, count),
                targets.view(first, count).len() as u64,
                "a view is as long as its sizes say"
            );
        }
        // The largest view of chunks of `n` records: the heads of `n`, and the most list bytes
        // any `n` consecutive records hold. Chunks of 2 hold 28, 28 and, the short last one, 42;
        // records 1..3 hold 56.
        assert_eq!(sizes.largest_view(1), 8 + 8 + 42);
        assert_eq!(sizes.largest_view(2), 8 + 16 + 56);
        // Chunks 0..3 and the short 3..5 hold 56 and 42; records 2..5 hold 70.
        assert_eq!(sizes.largest_view(3), 8 + 24 + 70);
        // Chunks 0..4 and 4..5 hold 56 and 42; records 1..5 hold 98.
        assert_eq!(sizes.largest_view(4), 8 + 32 + 98);
        assert_eq!(sizes.largest_view(5), 8 + 40 + 98);
        // A chunk larger than the file is the file.
        assert_eq!(sizes.largest_view(9), sizes.largest_view(5));
        assert_eq!(sizes.largest_view(0), 0);
        // So no chunk's view is larger, and a larger chunk never has a smaller largest view.
        for n in 1..=5u64 {
            for first in (0..5).step_by(n as usize) {
                let count = n.min(5 - first);
                assert!(
                    sizes.view_bytes(first, count) <= sizes.largest_view(n),
                    "chunk {first}..{} of chunks of {n}",
                    first + count
                );
            }
            assert!(sizes.largest_view(n) <= sizes.largest_view(n + 1));
        }
        // `create` reads no lists: there are no views.
        let none = ListSizes::none();
        assert_eq!((none.section_bytes(), none.largest_view(1000)), (0, 0));
        let only = ListSizes::section_only(1234);
        assert_eq!((only.section_bytes(), only.largest_view(1000)), (1234, 0));
    }
}
