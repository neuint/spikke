//! What a barrier does to the lists: every move leaves one list and joins another, every
//! connect joins one, and holes that outweigh the entries in use are compacted.

use std::ops::Range;

use crate::domain::format::Position;
use crate::domain::synapse_target::connect::Connect;
use crate::domain::synapse_target::layout::{self, HEADS_START, LINK_BYTES, NO_INDEX};
use crate::domain::synapse_target::moves::{self, Moves};
use crate::domain::synapse_target::targets::SynapseTargets;

/// Where [`SynapseTargets::append`] or [`SynapseTargets::remove`] wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Linked {
    /// Byte of the entry added or taken out.
    pub entry: u64,
    /// Byte of the 8 link bytes that were changed: a head or an entry's next.
    pub link: u64,
}

/// What [`SynapseTargets::apply_barrier`] changed of a section.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Applied {
    /// Every link the barrier wrote, removals first.
    pub linked: Vec<Linked>,
    /// Whether the heap was compacted after them ([`SynapseTargets::compact`]): then the whole
    /// section changed, and `linked` names bytes that may hold other entries now.
    pub compacted: bool,
}

impl Applied {
    /// Whether no byte of the section changed.
    #[cfg(test)]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.linked.is_empty() && !self.compacted
    }

    /// The byte ranges of `targets`, the section this was applied to, that a write or an upload
    /// must cover: those of [`written`], or the whole section after a compaction. None when
    /// nothing changed.
    #[must_use]
    pub fn written(&self, targets: &SynapseTargets) -> Vec<Range<u64>> {
        if self.compacted {
            let whole: Range<u64> = 0..targets.used_bytes();
            return vec![whole];
        }
        if self.linked.is_empty() {
            return Vec::new();
        }
        written(&self.linked, layout::entry_bytes(targets.dimensions))
    }
}

/// The byte ranges an upload must cover after `linked`: the free pointer, each entry and each
/// link.
#[must_use]
pub fn written(linked: &[Linked], entry_bytes: u64) -> Vec<Range<u64>> {
    let mut ranges: Vec<Range<u64>> = Vec::with_capacity(1 + 2 * linked.len());
    ranges.push(0..HEADS_START);
    for one in linked {
        ranges.push(one.entry..one.entry + entry_bytes);
        ranges.push(one.link..one.link + LINK_BYTES);
    }
    ranges
}

impl SynapseTargets {
    /// Makes the lists follow the tick's changes of destination, then adds the connects: first
    /// every synapse whose final destination ([`final_destinations`]) isn't its list leaves it,
    /// then every synapse that ends in a node of this file and isn't in its list yet joins it,
    /// with the connects, by source and then synapse index (a connect's [`NO_INDEX`] after its
    /// source's synapses). A change of a synapse that isn't one of the network (a source outside
    /// the space, an index past `EDGES`) changes nothing. Last, when the holes take more bytes
    /// than the entries in use, it compacts the heap in place ([`SynapseTargets::compact`]): at
    /// every barrier, with changes or without, so the rule depends on the lists alone. Returns
    /// every link it wrote, removals first, and whether it compacted.
    ///
    /// # Panics
    ///
    /// If a connect's target isn't a node of the file.
    pub fn apply_barrier(&mut self, moves: &Moves, connects: &[Connect]) -> Applied {
        let mut linked: Vec<Linked> = Vec::new();
        let mut joins: Vec<(u64, u32, u64)> = Vec::new();
        if !moves.is_empty() {
            if self.located.is_none() {
                self.located = Some(self.locate());
            }
            let in_file: Range<u64> = self.first_node..self.first_node + self.nodes;
            let space: u64 = self.dimensions.node_count();
            for (source, index, destination) in moves::final_destinations(moves, self.edges) {
                if source >= space || u64::from(index) >= self.edges {
                    continue;
                }
                let now: Option<u64> = self
                    .located
                    .as_ref()
                    .and_then(|located| located.get(source, index, self.edges));
                let wanted: Option<u64> = in_file
                    .contains(&destination)
                    .then(|| destination - self.first_node);
                if let Some(record) = now
                    && wanted != now
                {
                    let position: Position = self.dimensions.position(source);
                    linked.extend(self.remove(record, &position, index));
                }
                if let Some(record) = wanted
                    && wanted != now
                {
                    joins.push((source, index, record));
                }
            }
        }
        for connect in connects {
            let record: u64 = connect
                .to
                .checked_sub(self.first_node)
                .expect("a connect's target is a node of the file");
            joins.push((connect.source, NO_INDEX, record));
        }
        joins.sort_unstable();
        // Exactly the bytes the appends need: `resize` alone may double the capacity.
        let appended: u64 = joins.len() as u64 * layout::entry_bytes(self.dimensions);
        self.bytes.reserve_exact(Self::index(appended));
        linked.reserve_exact(joins.len());
        for (source, index, record) in joins {
            let position: Position = self.dimensions.position(source);
            linked.push(self.append(record, &position, index));
        }
        let compacted = self.holes_bytes() > self.live_bytes();
        if compacted {
            self.compact();
        }
        Applied { linked, compacted }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::synapse_target::testing;

    #[test]
    fn written_covers_free_pointer_entries_and_links() {
        let ranges = written(
            &[Linked {
                entry: 76,
                link: 54,
            }],
            14,
        );
        assert_eq!(ranges, [0..8, 76..90, 54..62]);
    }

    #[test]
    fn a_move_leaves_one_list_and_joins_another() {
        let mut targets = testing::built();
        let used = targets.used_bytes();
        let connects = [Connect { source: 0, to: 2 }];
        targets.apply_barrier(&testing::moves(&testing::scenario_changes()), &connects);
        assert_eq!(testing::firsts(&targets, 0), [(3, 0), (2, 0)]);
        assert_eq!(
            testing::firsts(&targets, 2),
            [(1, 0), (3, 1), (0, NO_INDEX), (4, 1)]
        );
        assert!(targets.as_bytes()[76..90].iter().all(|&byte| byte == 0));
        assert_eq!(targets.used_bytes(), used + 28);
    }

    #[test]
    fn a_synapse_that_ends_where_it_was_stays() {
        let mut targets = testing::built();
        let before = targets.as_bytes().to_vec();
        let changes = [
            testing::change(4, 1, None, 3),
            testing::change(4, 1, Some((2, 0)), 0),
        ];
        assert!(
            targets
                .apply_barrier(&testing::moves(&changes), &[])
                .is_empty()
        );
        assert_eq!(targets.as_bytes(), before);
    }

    #[test]
    fn a_move_out_of_the_file_only_removes() {
        let mut targets = testing::small();
        let used = targets.used_bytes();
        targets.apply_barrier(&testing::moves(&[testing::change(4, 1, None, 4)]), &[]);
        assert_eq!(testing::firsts(&targets, 0), [(3, 0), (2, 0)]);
        assert_eq!(targets.used_bytes(), used);
    }

    #[test]
    fn a_move_into_the_file_from_outside_only_appends() {
        let mut targets = testing::small();
        let used = targets.used_bytes();
        targets.apply_barrier(&testing::moves(&[testing::change(4, 0, None, 1)]), &[]);
        assert_eq!(testing::firsts(&targets, 1), [(4, 0)]);
        assert_eq!(testing::firsts(&targets, 0), [(3, 0), (4, 1), (2, 0)]);
        assert_eq!(targets.used_bytes(), used + 14);
    }

    #[test]
    fn the_located_map_follows_appends_and_removes() {
        let mut targets = testing::built();
        targets.apply_barrier(&testing::moves(&[testing::change(4, 1, None, 2)]), &[]);
        targets.apply_barrier(&testing::moves(&[testing::change(4, 1, None, 0)]), &[]);
        let mut fresh =
            SynapseTargets::from_bytes(testing::shape(), targets.as_bytes().to_vec()).unwrap();
        fresh.apply_barrier(&testing::moves(&[testing::change(3, 0, None, 0)]), &[]);
        assert_eq!(targets.located, fresh.located);
        assert_eq!(targets.located.as_ref().unwrap().get(4, 1, 2), Some(0));
    }

    #[test]
    fn a_change_of_a_synapse_that_isnt_one_changes_nothing() {
        let mut targets = testing::built();
        let before = targets.as_bytes().to_vec();
        let changes = [
            testing::change(9, 0, Some((0, 0)), 1),
            testing::change(4, 2, Some((0, 0)), 1),
        ];
        assert!(
            targets
                .apply_barrier(&testing::moves(&changes), &[])
                .is_empty()
        );
        assert_eq!(targets.as_bytes(), before);
    }

    #[test]
    fn a_barrier_reserves_exactly_what_it_appends() {
        // As a run reads them: into room for what it plans for (`sections::read_targets`).
        let mut bytes: Vec<u8> = Vec::with_capacity(1000);
        bytes.extend_from_slice(testing::built().as_bytes());
        let mut targets = SynapseTargets::from_bytes(testing::shape(), bytes).unwrap();
        let capacity = targets.bytes.capacity();
        assert!(capacity >= 1000);
        targets.apply_barrier(&testing::moves(&[testing::change(4, 0, None, 1)]), &[]);
        assert_eq!(
            targets.bytes.capacity(),
            capacity,
            "within the room reserved"
        );
        let mut tight = testing::built();
        tight.bytes.shrink_to_fit();
        let used = tight.used_bytes();
        let connects = [Connect { source: 0, to: 1 }, Connect { source: 1, to: 1 }];
        tight.apply_barrier(
            &testing::moves(&[testing::change(4, 0, None, 1)]),
            &connects,
        );
        assert_eq!(tight.used_bytes(), used + 3 * 14);
        assert_eq!(
            tight.bytes.capacity() as u64,
            used + 3 * 14,
            "no more than the appends"
        );
    }
}
