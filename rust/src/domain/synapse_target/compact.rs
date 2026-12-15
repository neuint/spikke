//! Compaction: every list in record order from the heap's start, in place.

use crate::domain::synapse_target::layout::{self, HEADS_START, LINK_BYTES};
use crate::domain::synapse_target::targets::SynapseTargets;

impl SynapseTargets {
    /// Bytes of the heap the lists use: their entries.
    #[must_use]
    pub fn live_bytes(&self) -> u64 {
        self.live * layout::entry_bytes(self.dimensions)
    }

    /// Bytes of the heap no list uses: the holes `remove` left.
    #[must_use]
    pub fn holes_bytes(&self) -> u64 {
        self.used_bytes() - layout::heads_bytes(self.nodes) - self.live_bytes()
    }

    /// Writes the heap again with no holes: every list in record order, its entries in list
    /// order, one after the other from the heap's start; the heads point at their new places
    /// and the free pointer at the end of the last. The bytes depend on the lists alone, not on
    /// the history that made them: they are [`SynapseTargets::view`] of every record. In place,
    /// with nothing held but the section: each entry's link first gets the slot the entry goes
    /// to (and whether it ends its list), the entries are swapped into their slots, and the links
    /// are written last. The `located` map stays right: no entry changes its list.
    pub fn compact(&mut self) {
        let heads: u64 = layout::heads_bytes(self.nodes);
        let entry: u64 = layout::entry_bytes(self.dimensions);
        let next: u64 = self.next_offset();
        let slot_byte = |slot: u64| heads + slot * entry;
        // A slot past the heap marks the last entry of a list; a hole's link is 0.
        const LAST: u64 = 1 << 63;
        let mut slot: u64 = 0;
        for record in 0..self.nodes {
            let head: u64 = HEADS_START + LINK_BYTES * record;
            let mut link: u64 = self.read_u64(head);
            if link != 0 {
                self.write_u64(head, slot_byte(slot));
            }
            while link != 0 {
                let following: u64 = self.read_u64(link + next);
                let mark: u64 = if following == 0 { LAST } else { 0 };
                self.write_u64(link + next, (slot + 1) | mark);
                slot += 1;
                link = following;
            }
        }
        debug_assert_eq!(slot, self.live, "the lists reach every entry in use");
        let size: usize = Self::index(entry);
        let slots: u64 = (self.used_bytes() - heads) / entry;
        for at in 0..slots {
            loop {
                let mark: u64 = self.read_u64(slot_byte(at) + next);
                if mark == 0 {
                    break;
                }
                let goes: u64 = (mark & !LAST) - 1;
                if goes == at {
                    break;
                }
                let (low, high) = (at.min(goes), at.max(goes));
                let (start, other) = (Self::index(slot_byte(low)), Self::index(slot_byte(high)));
                let (left, right) = self.bytes.split_at_mut(other);
                left[start..start + size].swap_with_slice(&mut right[..size]);
            }
        }
        for at in 0..self.live {
            let link: u64 = slot_byte(at) + next;
            let mark: u64 = self.read_u64(link);
            let value: u64 = if mark & LAST != 0 {
                0
            } else {
                slot_byte(at + 1)
            };
            self.write_u64(link, value);
        }
        let used: u64 = slot_byte(self.live);
        self.bytes.truncate(Self::index(used));
        self.write_u64(0, used);
        self.changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::ops::Range;

    use crate::domain::format::{Dimensions, Position, Shape};
    use crate::domain::synapse_target::layout::{self, Entry};
    use crate::domain::synapse_target::moves::{Moves, OwnMove};
    use crate::domain::synapse_target::testing;

    /// The lists of every record of `targets`, in list order.
    fn all_lists(targets: &SynapseTargets) -> Vec<Vec<Entry>> {
        (0..targets.node_count())
            .map(|record| targets.entries(record))
            .collect()
    }

    #[test]
    fn compact_keeps_every_list_in_order() {
        let mut targets = testing::built();
        targets.append(1, &testing::pos(2), 0);
        targets.remove(0, &testing::pos(4), 1).expect("in the list");
        targets.remove(2, &testing::pos(1), 0).expect("in the list");
        targets.set_written();
        let lists = all_lists(&targets);
        assert_eq!(targets.live_bytes(), 5 * 14);
        assert_eq!(targets.holes_bytes(), 2 * 14);
        targets.compact();
        assert_eq!(all_lists(&targets), lists);
        assert_eq!(targets.holes_bytes(), 0);
        assert_eq!(targets.live_bytes(), 5 * 14);
        assert_eq!(targets.used_bytes(), layout::heads_bytes(5) + 5 * 14);
        assert_eq!(targets.as_bytes().len() as u64, targets.used_bytes());
        assert!(targets.is_changed(), "a compaction changes the section");
        // Each list in record order, its entries one after the other.
        let heads: Vec<u64> = (0..5)
            .map(|record| targets.read_u64(8 + 8 * record))
            .collect();
        assert_eq!(heads, [48, 76, 90, 0, 104]);
        assert_eq!(targets.read_u64(48 + 6), 62);
        assert_eq!(targets.read_u64(62 + 6), 0);
        let again =
            SynapseTargets::from_bytes(testing::shape(), targets.as_bytes().to_vec()).unwrap();
        assert_eq!(again, targets);
        assert_eq!(again.holes_bytes(), 0);
    }

    #[test]
    fn a_barrier_compacts_when_holes_outweigh_entries() {
        let mut targets = testing::small();
        assert_eq!(targets.live_bytes(), 4 * 14);
        let moved = |pairs: &[(u64, u32, u64)]| -> Moves {
            let own = pairs
                .iter()
                .map(|&(source, index, to)| OwnMove::new(source, index, 2, to))
                .collect();
            Moves::new(own, Vec::new())
        };
        let applied = targets.apply_barrier(&moved(&[(4, 1, 1), (3, 0, 1)]), &[]);
        assert!(!applied.compacted);
        assert_eq!(targets.holes_bytes(), 2 * 14);
        // Holes equal to the entries stay.
        let applied = targets.apply_barrier(&moved(&[(4, 1, 2), (3, 0, 2)]), &[]);
        assert!(!applied.compacted);
        assert_eq!(targets.holes_bytes(), 4 * 14);
        assert_eq!(targets.live_bytes(), 4 * 14);
        // One more hole outweighs them.
        let applied = targets.apply_barrier(&moved(&[(2, 0, 1)]), &[]);
        assert!(applied.compacted);
        let whole: Range<u64> = 0..targets.used_bytes();
        assert_eq!(applied.written(&targets), [whole]);
        assert_eq!(targets.holes_bytes(), 0);
        assert_eq!(targets.used_bytes(), layout::heads_bytes(3) + 4 * 14);
        assert_eq!(testing::firsts(&targets, 0), []);
        assert_eq!(testing::firsts(&targets, 1), [(2, 0)]);
        assert_eq!(testing::firsts(&targets, 2), [(1, 0), (3, 0), (4, 1)]);
        // The lists are found where they are now.
        let fresh =
            SynapseTargets::from_bytes(testing::small_file(), targets.as_bytes().to_vec()).unwrap();
        targets.apply_barrier(&moved(&[(1, 0, 0)]), &[]);
        let mut again = fresh;
        again.apply_barrier(&moved(&[(1, 0, 0)]), &[]);
        assert_eq!(targets, again);
        assert_eq!(testing::firsts(&targets, 0), [(1, 0)]);
        assert_eq!(testing::firsts(&targets, 2), [(3, 0), (4, 1)]);
    }

    #[test]
    fn compaction_is_the_same_for_any_history_with_the_same_lists() {
        // Two moves at two barriers.
        let mut one = testing::small();
        one.apply_barrier(&testing::moves(&[testing::change(4, 1, None, 1)]), &[]);
        one.apply_barrier(&testing::moves(&[testing::change(4, 1, None, 2)]), &[]);
        // The same lists, appended in another order, and two holes elsewhere.
        let mut other = SynapseTargets::new(testing::small_file());
        other.append(2, &testing::pos(1), 0);
        other.append(1, &testing::pos(2), 0);
        other.append(0, &testing::pos(3), 0);
        other.append(1, &testing::pos(0), 1);
        other.append(0, &testing::pos(2), 0);
        other.append(2, &testing::pos(4), 1);
        other.remove(1, &testing::pos(2), 0).expect("in the list");
        other.remove(1, &testing::pos(0), 1).expect("in the list");
        assert_eq!(all_lists(&one), all_lists(&other));
        assert_eq!(one.holes_bytes(), other.holes_bytes());
        assert_ne!(one.as_bytes(), other.as_bytes());
        let changes = [
            testing::change(3, 0, None, 1),
            testing::change(2, 0, None, 1),
            testing::change(1, 0, None, 0),
        ];
        assert!(one.apply_barrier(&testing::moves(&changes), &[]).compacted);
        assert!(
            other
                .apply_barrier(&testing::moves(&changes), &[])
                .compacted
        );
        assert_eq!(one, other);
    }

    #[test]
    fn compacting_in_place_gives_the_view_of_every_record() {
        let mut next = testing::numbers(7);
        for round in 0..100 {
            let sizes: Vec<u32> = (0..1 + next(3)).map(|_| 1 + next(4) as u32).collect();
            let dimensions = Dimensions::try_new(&sizes).unwrap();
            let shape = Shape::try_new(dimensions, 3).unwrap();
            let nodes = shape.nodes;
            let mut targets = SynapseTargets::new(shape);
            let mut held: Vec<(u64, Position, u32)> = Vec::new();
            for _ in 0..next(40) {
                if !held.is_empty() && next(3) == 0 {
                    let (record, source, index) = held.remove(next(held.len() as u64) as usize);
                    targets.remove(record, &source, index).expect("in the list");
                } else {
                    let source = dimensions.position(next(nodes));
                    let (record, index) = (next(nodes), next(3) as u32);
                    targets.append(record, &source, index);
                    held.push((record, source, index));
                }
            }
            let lists = all_lists(&targets);
            let view = targets.view(0, nodes);
            targets.compact();
            assert_eq!(targets.as_bytes(), view, "round {round}");
            assert_eq!(all_lists(&targets), lists, "round {round}");
            assert_eq!(targets.holes_bytes(), 0);
            let again = SynapseTargets::from_bytes(shape, targets.as_bytes().to_vec()).unwrap();
            assert_eq!(again, targets);
        }
    }
}
