//! A section read from a file or taken from a peer: refused unless every list is whole.

use crate::domain::format::Shape;
use crate::domain::synapse_target::layout::{self, Entry, HEADS_START, LINK_BYTES, NO_INDEX};
use crate::domain::synapse_target::targets::SynapseTargets;
use crate::platform::error;

impl SynapseTargets {
    /// Takes bytes read from a file, after checking them: the length, the free pointer, every
    /// link, that the lists together reach every entry at most once, and that every entry they
    /// reach is a synapse of the network: its source a position of the space, its index one of
    /// the source's edges or [`NO_INDEX`].
    pub fn from_bytes(shape: Shape, bytes: Vec<u8>) -> error::Result<SynapseTargets> {
        let mut targets = SynapseTargets {
            bytes,
            nodes: shape.nodes,
            dimensions: shape.dimensions,
            first_node: shape.first_node,
            edges: shape.edges_per_node,
            located: None,
            live: 0,
            changed: false,
        };
        targets.live = targets.check()?;
        Ok(targets)
    }

    /// Checks the bytes (see [`SynapseTargets::from_bytes`]) and returns how many entries the
    /// lists reach.
    fn check(&self) -> error::Result<u64> {
        let heads: u64 = layout::heads_bytes(self.nodes);
        let entry: u64 = layout::entry_bytes(self.dimensions);
        let length: u64 = self.bytes.len() as u64;
        if length < heads || !(length - heads).is_multiple_of(entry) {
            return Err(format!(
                "synapseTarget of {length} bytes isn't {heads} bytes of heads and whole entries"
            )
            .into());
        }
        let used: u64 = self.used_bytes();
        if used != length {
            return Err(format!("synapseTarget says {used} bytes are used of {length}").into());
        }
        let entries: u64 = (length - heads) / entry;
        let mut seen: Vec<bool> = vec![false; Self::index(entries)];
        for record in 0..self.nodes {
            let mut link: u64 = self.read_u64(HEADS_START + LINK_BYTES * record);
            let mut steps: u64 = 0;
            while link != 0 {
                steps += 1;
                if steps > entries + 1 {
                    return Err(format!("the list of node {record} doesn't end").into());
                }
                // `checked_add`: a hostile link near `u64::MAX` must be refused, not wrap.
                let end: Option<u64> = link.checked_add(entry);
                if link < heads
                    || !(link - heads).is_multiple_of(entry)
                    || end.is_none_or(|end| end > used)
                {
                    return Err(format!(
                        "the list of node {record} has a link to byte {link}, which \
                         starts no entry"
                    )
                    .into());
                }
                let slot: usize = Self::index((link - heads) / entry);
                if seen[slot] {
                    return Err(format!("the entry at byte {link} is in two lists").into());
                }
                seen[slot] = true;
                // A source outside the space would be found by no synapse of it.
                let found: Entry = self.entry_at(link);
                if self.dimensions.index_of(&found.source).is_none() {
                    return Err(format!(
                        "the entry at byte {link}, in the list of node {record}, has a source \
                         outside the space"
                    )
                    .into());
                }
                if found.index != NO_INDEX && u64::from(found.index) >= self.edges {
                    return Err(format!(
                        "the entry at byte {link}, in the list of node {record}, is synapse {} \
                         of a source with {} edges",
                        found.index, self.edges
                    )
                    .into());
                }
                link = self.read_u64(link + self.next_offset());
            }
        }
        // Entries no list reaches are holes left by `remove`, which zero-fills them; compaction
        // reads every slot, so a hole with any other byte would move an entry or wrap a slot.
        let mut live: u64 = 0;
        for (slot, &reached) in seen.iter().enumerate() {
            if reached {
                live += 1;
                continue;
            }
            let start: u64 = heads + slot as u64 * entry;
            let bytes: &[u8] = &self.bytes[Self::index(start)..Self::index(start + entry)];
            if bytes.iter().any(|&byte| byte != 0) {
                return Err(format!(
                    "the entry at byte {start} is in no list, but isn't a hole of zeros"
                )
                .into());
            }
        }
        Ok(live)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::synapse_target::barrier::Linked;
    use crate::domain::synapse_target::layout;
    use crate::domain::synapse_target::testing;

    #[test]
    fn from_bytes_round_trips() {
        let targets = testing::built();
        let again =
            SynapseTargets::from_bytes(testing::shape(), targets.as_bytes().to_vec()).unwrap();
        assert_eq!(again, targets);
        let empty = SynapseTargets::new(testing::shape());
        assert!(SynapseTargets::from_bytes(testing::shape(), empty.as_bytes().to_vec()).is_ok());
    }

    #[test]
    fn from_bytes_accepts_holes() {
        let mut targets = testing::built();
        targets.remove(0, &testing::pos(4), 1);
        targets.remove(0, &testing::pos(3), 0);
        let again =
            SynapseTargets::from_bytes(testing::shape(), targets.as_bytes().to_vec()).unwrap();
        assert_eq!(again, targets);
    }

    #[test]
    fn from_bytes_refuses_a_hole_that_is_not_zeros() {
        // Compaction reads every slot of the heap, holes too: a hole with a mark would move an
        // entry, so a section whose holes aren't zeros must be refused before it compacts.
        let mut targets = testing::built();
        let hole: Linked = targets
            .remove(0, &testing::pos(4), 1)
            .expect("the synapse is in the list");
        let good = targets.as_bytes().to_vec();
        let start: usize = SynapseTargets::index(hole.entry);
        let size: usize = SynapseTargets::index(layout::entry_bytes(testing::shape().dimensions));
        for at in [start, start + 2, start + size - 8, start + size - 1] {
            let mut bytes = good.clone();
            bytes[at] = 1;
            let refused = SynapseTargets::from_bytes(testing::shape(), bytes);
            assert!(
                refused.is_err(),
                "a hole with byte {} set must be refused",
                at - start
            );
        }
        assert!(SynapseTargets::from_bytes(testing::shape(), good).is_ok());
    }

    #[test]
    fn from_bytes_refuses_damage() {
        let good = testing::built().as_bytes().to_vec();
        let with = |at: usize, value: u64| -> Vec<u8> {
            let mut bytes = good.clone();
            bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
            bytes
        };
        let cases: Vec<Vec<u8>> = vec![
            with(54, 200),
            with(54, 16),
            with(54, 77),
            with(96, 48),
            with(0, 118),
            // Links so near the end of u64 that adding an entry's size would wrap, on the
            // entry grid (heads 48 + k * 14).
            with(54, u64::MAX - 9),
            with(8, u64::MAX - 9),
            with(0, u64::MAX),
            // n1's head into the middle of n0's list: an entry reached twice.
            with(16, 76),
            good[..good.len() - 1].to_vec(),
            [good.clone(), vec![0; 14]].concat(),
            // The source of n0's first entry at coordinate 5 of a dimension of size 5.
            [&good[..48], &5u16.to_le_bytes(), &good[50..]].concat(),
        ];
        for (number, bytes) in cases.into_iter().enumerate() {
            assert!(
                SynapseTargets::from_bytes(testing::shape(), bytes).is_err(),
                "case {number}"
            );
        }
    }

    #[test]
    fn from_bytes_counts_the_entries_in_use() {
        let mut targets = testing::built();
        targets.remove(0, &testing::pos(4), 1).expect("in the list");
        let again =
            SynapseTargets::from_bytes(testing::shape(), targets.as_bytes().to_vec()).unwrap();
        assert_eq!(again.live_bytes(), 5 * 14);
        assert_eq!(again.holes_bytes(), 14);
        assert_eq!(SynapseTargets::new(testing::shape()).live_bytes(), 0);
    }

    #[test]
    fn from_bytes_refuses_an_index_past_the_edges() {
        let mut targets = SynapseTargets::new(testing::shape());
        targets.append(1, &testing::pos(3), 2);
        let message = SynapseTargets::from_bytes(testing::shape(), targets.as_bytes().to_vec())
            .unwrap_err()
            .to_string();
        assert!(
            message.contains("is synapse 2 of a source with 2 edges"),
            "{message}"
        );
        let mut added = SynapseTargets::new(testing::shape());
        added.append(1, &testing::pos(3), NO_INDEX);
        assert!(SynapseTargets::from_bytes(testing::shape(), added.as_bytes().to_vec()).is_ok());
    }
}
