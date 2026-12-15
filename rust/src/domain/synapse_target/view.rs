//! A chunk's view: the lists of its records alone, as the GPU reads them.

use crate::domain::synapse_target::layout::{self, HEADS_START, LINK_BYTES};
use crate::domain::synapse_target::targets::SynapseTargets;
use crate::platform::error;
use crate::platform::progress;

/// Largest view the shader can address: its links are `u32` offsets in the shader.
const MAX_VIEW_BYTES: u64 = 1 << 32;

/// The largest view of a chunk's lists ([`SynapseTargets::view`]) a GPU whose largest storage
/// binding is `binding_cap` bytes holds: that, or 4 GiB.
#[must_use]
pub fn view_cap(binding_cap: u64) -> u64 {
    binding_cap.min(MAX_VIEW_BYTES)
}

/// Refuses a buffer of `bytes` for the views of a chunk's lists that is past [`view_cap`].
pub fn check_fits(bytes: u64, binding_cap: u64) -> error::Result<()> {
    let cap: u64 = view_cap(binding_cap);
    if bytes > cap {
        return Err(format!(
            "the views of a chunk's incoming lists (synapseTarget) need {}, past the {} one \
             binding can hold; use a smaller --gpu-budget",
            progress::human_bytes(bytes),
            progress::human_bytes(cap)
        )
        .into());
    }
    Ok(())
}

impl SynapseTargets {
    /// The lists of the records `first_record..first_record + count` of the file, in the layout
    /// of the section made for them alone: what the GPU holds for a chunk of those nodes (binding
    /// 16). Bytes 0..8 hold its length, the head of record `first_record + j` is at `8 + 8j`, and
    /// the entries follow with no hole, each list in record order and in list order, linked
    /// within the view. The view of every record is the section compacted.
    ///
    /// # Panics
    ///
    /// If the records aren't records of the file.
    #[must_use]
    pub fn view(&self, first_record: u64, count: u64) -> Vec<u8> {
        assert!(
            first_record
                .checked_add(count)
                .is_some_and(|end| end <= self.nodes),
            "records {first_record}..+{count} aren't among the file's {}",
            self.nodes
        );
        let next: usize = Self::index(self.next_offset());
        let mut bytes: Vec<u8> = vec![0; Self::index(layout::heads_bytes(count))];
        for j in 0..count {
            let mut link: u64 = self.read_u64(HEADS_START + LINK_BYTES * (first_record + j));
            // The byte of the link in the view that leads to the entry copied next.
            let mut previous: usize = Self::index(HEADS_START + LINK_BYTES * j);
            while link != 0 {
                let at: usize = bytes.len();
                let start: usize = Self::index(link);
                bytes.extend_from_slice(&self.bytes[start..start + next]);
                bytes.extend_from_slice(&0u64.to_le_bytes());
                bytes[previous..previous + 8].copy_from_slice(&(at as u64).to_le_bytes());
                previous = at + next;
                link = self.read_u64(link + self.next_offset());
            }
        }
        let length: u64 = bytes.len() as u64;
        bytes[..8].copy_from_slice(&length.to_le_bytes());
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::format::Dimensions;
    use crate::domain::format::decode_position;
    use crate::domain::synapse_target::layout::{Entry, INDEX_BYTES, NO_INDEX};
    use crate::domain::synapse_target::testing;

    #[test]
    fn check_fits_refuses_past_4_gib_and_the_binding_cap() {
        assert!(check_fits(1 << 32, u64::MAX).is_ok());
        assert!(check_fits((1 << 32) + 1, u64::MAX).is_err());
        assert!(check_fits(1000, 1000).is_ok());
        let message = check_fits(1001, 1000).unwrap_err().to_string();
        assert!(
            message.contains("(synapseTarget) need 1.0 KB, past the"),
            "{message}"
        );
        assert!(message.ends_with("use a smaller --gpu-budget"), "{message}");
        assert_eq!(view_cap(1000), 1000);
        assert_eq!(view_cap(u64::MAX), 1 << 32);
    }

    /// Walks the list of record `j` of a view as the shader does: from its head, by the links,
    /// each entry read at the byte the link gives.
    fn view_list(view: &[u8], dimensions: Dimensions, j: u64) -> Vec<Entry> {
        let read = |at: u64| -> u64 {
            let at = at as usize;
            u64::from_le_bytes(view[at..at + 8].try_into().expect("8 bytes"))
        };
        let to = dimensions.edge_to_bytes() as usize;
        let mut entries: Vec<Entry> = Vec::new();
        let mut link = read(HEADS_START + LINK_BYTES * j);
        while link != 0 {
            let at = link as usize;
            let index: [u8; 4] = view[at + to..at + to + 4].try_into().expect("4 bytes");
            entries.push(Entry {
                source: decode_position(&view[at..at + to]),
                index: u32::from_le_bytes(index),
            });
            link = read(link + to as u64 + INDEX_BYTES);
        }
        entries
    }

    #[test]
    fn a_view_holds_the_lists_of_its_records() {
        let mut targets = testing::built();
        // A hole in node 0's list, and an entry past it in node 2's.
        targets.remove(0, &testing::pos(4), 1).expect("in the list");
        targets.append(2, &testing::pos(4), NO_INDEX);
        for (first, count) in [(0, 5), (1, 3), (2, 1), (3, 2), (4, 1), (1, 0)] {
            let view = targets.view(first, count);
            let lists: u64 = (first..first + count)
                .map(|record| targets.entries(record).len() as u64 * 14)
                .sum();
            assert_eq!(
                view.len() as u64,
                8 + 8 * count + lists,
                "the view of {count} records from {first}"
            );
            let length = u64::from_le_bytes(view[..8].try_into().expect("8 bytes"));
            assert_eq!(length, view.len() as u64, "bytes 0..8 hold its length");
            for j in 0..count {
                assert_eq!(
                    view_list(&view, targets.dimensions(), j),
                    targets.entries(first + j),
                    "record {} as record {j} of the view from {first}",
                    first + j
                );
            }
        }
        // Each list in record order, its entries one after the other, from the end of the heads.
        let view = targets.view(1, 3);
        let heads: Vec<u64> = (0..3)
            .map(|j| u64::from_le_bytes(view[8 + 8 * j..16 + 8 * j].try_into().unwrap()))
            .collect();
        assert_eq!(heads, [0, 32, 0], "only node 2 has a list among nodes 1..4");
        // The view of every record is the section compacted.
        let whole = targets.view(0, 5);
        targets.compact();
        assert_eq!(whole, targets.as_bytes());
    }
}
