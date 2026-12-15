//! One list at a time: appending an entry, removing one, and walking the entries.

use std::collections::HashMap;

use crate::domain::format::{Position, decode_position, encode_position};
use crate::domain::synapse_target::barrier::Linked;
use crate::domain::synapse_target::layout::{self, Entry, HEADS_START, LINK_BYTES, NO_INDEX};
use crate::domain::synapse_target::located::Located;
use crate::domain::synapse_target::targets::SynapseTargets;

impl SynapseTargets {
    /// Adds `source` and the synapse `index` to the end of the list of node `record` of the file.
    ///
    /// # Panics
    ///
    /// If `record` isn't a node of the file.
    pub fn append(&mut self, record: u64, source: &Position, index: u32) -> Linked {
        assert!(
            record < self.nodes,
            "record {record} is past the file's {} nodes",
            self.nodes
        );
        let mut link: u64 = HEADS_START + LINK_BYTES * record;
        loop {
            let next: u64 = self.read_u64(link);
            if next == 0 {
                break;
            }
            link = next + self.next_offset();
        }
        self.append_at(link, record, source, index)
    }

    /// [`SynapseTargets::append`] once the end of the list is known: `link` is the byte of the
    /// link that is 0 at its end (its head, when it is empty).
    pub(super) fn append_at(
        &mut self,
        link: u64,
        record: u64,
        source: &Position,
        index: u32,
    ) -> Linked {
        let to_bytes: u64 = self.dimensions.edge_to_bytes();
        let entry: u64 = self.used_bytes();
        let size: u64 = layout::entry_bytes(self.dimensions);
        self.bytes.resize(Self::index(entry + size), 0);
        let start: usize = Self::index(entry);
        let coordinates_end: usize = start + Self::index(to_bytes);
        encode_position(source, &mut self.bytes[start..coordinates_end]);
        self.bytes[coordinates_end..coordinates_end + 4].copy_from_slice(&index.to_le_bytes());
        self.write_u64(link, entry);
        self.write_u64(0, entry + size);
        self.live += 1;
        self.changed = true;
        if index != NO_INDEX && self.located.is_some() {
            let (source, edges) = (self.source_index(source), self.edges);
            if let Some(located) = self.located.as_mut() {
                located.insert(source, index, edges, record);
            }
        }
        Linked { entry, link }
    }

    /// Takes the first entry of the list of node `record` with this source and synapse index
    /// out of it: the link that pointed at it gets its own link, and its bytes become zeros.
    /// `None` if there is none.
    pub fn remove(&mut self, record: u64, source: &Position, index: u32) -> Option<Linked> {
        let mut link: u64 = HEADS_START + LINK_BYTES * record;
        loop {
            let entry: u64 = self.read_u64(link);
            if entry == 0 {
                return None;
            }
            let found: Entry = self.entry_at(entry);
            if found.source == *source && found.index == index {
                let next: u64 = self.read_u64(entry + self.next_offset());
                self.write_u64(link, next);
                let start: usize = Self::index(entry);
                let size: usize = Self::index(layout::entry_bytes(self.dimensions));
                self.bytes[start..start + size].fill(0);
                self.live -= 1;
                self.changed = true;
                if index != NO_INDEX && self.located.is_some() {
                    let (source, edges) = (self.source_index(source), self.edges);
                    if let Some(located) = self.located.as_mut() {
                        located.remove(source, index, edges);
                    }
                }
                return Some(Linked { entry, link });
            }
            link = entry + self.next_offset();
        }
    }

    fn source_index(&self, source: &Position) -> u64 {
        self.dimensions
            .index_of(source)
            .expect("an entry's source is a position of the space")
    }

    pub(super) fn entry_at(&self, entry: u64) -> Entry {
        let start: usize = Self::index(entry);
        let coordinates_end: usize = start + Self::index(self.dimensions.edge_to_bytes());
        let index: [u8; 4] = self.bytes[coordinates_end..coordinates_end + 4]
            .try_into()
            .expect("4 bytes");
        Entry {
            source: decode_position(&self.bytes[start..coordinates_end]),
            index: u32::from_le_bytes(index),
        }
    }

    /// The bytes the lists of the records `first..first + count` of the file take in a view
    /// ([`SynapseTargets::view`]): their entries, walked with nothing held.
    ///
    /// # Panics
    ///
    /// If the records aren't records of the file.
    #[must_use]
    pub fn list_bytes(&self, first: u64, count: u64) -> u64 {
        assert!(
            first
                .checked_add(count)
                .is_some_and(|end| end <= self.nodes),
            "records {first}..+{count} aren't among the file's {}",
            self.nodes
        );
        let (entry, next) = (layout::entry_bytes(self.dimensions), self.next_offset());
        let mut bytes = 0u64;
        for record in first..first + count {
            let mut link: u64 = self.read_u64(HEADS_START + LINK_BYTES * record);
            while link != 0 {
                bytes += entry;
                link = self.read_u64(link + next);
            }
        }
        bytes
    }

    /// The entries in the list of node `record`, in the order they were appended.
    #[must_use]
    pub fn entries(&self, record: u64) -> Vec<Entry> {
        let mut entries: Vec<Entry> = Vec::new();
        let mut link: u64 = self.read_u64(HEADS_START + LINK_BYTES * record);
        while link != 0 {
            entries.push(self.entry_at(link));
            link = self.read_u64(link + self.next_offset());
        }
        entries
    }

    /// Reads every list into the `located` map: dense for a file of the whole network
    /// ([`dense_located`]).
    pub(super) fn locate(&self) -> Located {
        let shape_is_whole = self.first_node == 0 && self.nodes == self.dimensions.node_count();
        let mut located: Located = if shape_is_whole && self.nodes < u64::from(u32::MAX) {
            Located::Dense(vec![u32::MAX; Self::index(self.nodes * self.edges)])
        } else {
            Located::Sparse(HashMap::new())
        };
        for record in 0..self.nodes {
            for entry in self.entries(record) {
                if entry.index != NO_INDEX {
                    let source: u64 = self.source_index(&entry.source);
                    located.insert(source, entry.index, self.edges, record);
                }
            }
        }
        located
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::synapse_target::testing;

    #[test]
    fn appends_link_each_list_in_order() {
        let targets = testing::built();
        assert_eq!(targets.used_bytes(), 132);
        assert_eq!(targets.read_u64(8), 48);
        assert_eq!(targets.read_u64(16), 0);
        assert_eq!(targets.read_u64(24), 62);
        assert_eq!(targets.read_u64(32), 0);
        assert_eq!(targets.read_u64(40), 104);
        assert_eq!(targets.read_u64(48 + 6), 76);
        assert_eq!(targets.read_u64(62 + 6), 118);
        assert_eq!(targets.read_u64(76 + 6), 90);
        assert_eq!(targets.read_u64(90 + 6), 0);
        assert_eq!(testing::firsts(&targets, 0), [(3, 0), (4, 1), (2, 0)]);
        assert_eq!(testing::firsts(&targets, 2), [(1, 0), (3, 1)]);
        assert!(targets.entries(1).is_empty());
        assert_eq!(testing::firsts(&targets, 4), [(0, 1)]);
    }

    #[test]
    fn a_section_read_is_unchanged_until_a_list_changes() {
        assert!(
            SynapseTargets::new(testing::shape()).is_changed(),
            "a new section"
        );
        let mut read =
            SynapseTargets::from_bytes(testing::shape(), testing::built().as_bytes().to_vec())
                .unwrap();
        assert!(!read.is_changed(), "as read");
        read.append(1, &testing::pos(2), 0);
        assert!(read.is_changed(), "after an append");
        read.set_written();
        assert!(!read.is_changed(), "once written");
        assert!(read.remove(0, &testing::pos(9), 0).is_none());
        assert!(!read.is_changed(), "after removing what isn't there");
        read.remove(0, &testing::pos(4), 1).expect("in the list");
        assert!(read.is_changed(), "after a remove");
    }

    #[test]
    fn append_reports_entry_and_link() {
        let mut targets = SynapseTargets::new(testing::shape());
        targets.append(0, &testing::pos(3), 0);
        targets.append(2, &testing::pos(1), 0);
        let linked = targets.append(0, &testing::pos(4), 1);
        assert_eq!(
            linked,
            Linked {
                entry: 76,
                link: 54
            }
        );
        assert_eq!(targets.append(1, &testing::pos(0), NO_INDEX).link, 16);
    }

    #[test]
    fn remove_unlinks_and_leaves_a_hole() {
        let mut targets = testing::built();
        let linked = targets.remove(0, &testing::pos(4), 1);
        assert_eq!(
            linked,
            Some(Linked {
                entry: 76,
                link: 54
            })
        );
        assert_eq!(targets.read_u64(54), 90);
        assert!(targets.as_bytes()[76..90].iter().all(|&byte| byte == 0));
        assert_eq!(targets.used_bytes(), 132);
        assert_eq!(testing::firsts(&targets, 0), [(3, 0), (2, 0)]);
    }

    #[test]
    fn remove_the_head() {
        let mut targets = testing::built();
        targets.remove(0, &testing::pos(4), 1);
        let linked = targets.remove(0, &testing::pos(3), 0);
        assert_eq!(linked, Some(Linked { entry: 48, link: 8 }));
        assert_eq!(targets.read_u64(8), 90);
        assert_eq!(testing::firsts(&targets, 0), [(2, 0)]);
    }

    #[test]
    fn remove_what_is_not_there() {
        let mut targets = testing::built();
        let before = targets.clone();
        assert_eq!(targets.remove(0, &testing::pos(4), 0), None);
        assert_eq!(targets.remove(1, &testing::pos(4), 1), None);
        assert_eq!(targets, before);
    }
}
