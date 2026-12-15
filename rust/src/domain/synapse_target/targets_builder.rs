//! Building the section of a new file, entry after entry, without walking a list for each.

use crate::domain::format::{Position, Shape};
use crate::domain::synapse_target::barrier::Linked;
use crate::domain::synapse_target::layout::{self, HEADS_START, LINK_BYTES};
use crate::domain::synapse_target::targets::SynapseTargets;
use crate::platform::error;

/// Builds the section of a new file, entry after entry in the order they are appended, without
/// walking a list for each one: it keeps where every list ends. A node that every synapse leads
/// to would otherwise make building take the square of the synapses. The section grows to at
/// most a limit, the RAM the plan leaves it; past it an append is an error.
pub struct TargetsBuilder {
    targets: SynapseTargets,
    /// For each record, the byte of the link that is 0 at the end of its list.
    tails: Vec<u64>,
    /// The most bytes the section may take.
    limit: u64,
}

/// The `synapseTarget` section of a new file of `shape` whose nodes have as many synapses leading
/// to them as from them: its heads and `EDGES` entries a node. Exact for a whole network, where
/// every synapse leads into the file; a part's share of the network's otherwise.
#[must_use]
pub fn new_section_bytes(shape: Shape) -> u64 {
    layout::heads_bytes(shape.nodes).saturating_add(
        shape
            .edge_count()
            .saturating_mul(layout::entry_bytes(shape.dimensions)),
    )
}

impl TargetsBuilder {
    /// Empty lists for the nodes of `shape`, which may take up to `limit` bytes: room for
    /// [`new_section_bytes`] is made at once, the whole network's lists, and the rest of a
    /// part's, if they are more, as they grow.
    pub fn try_new(shape: Shape, limit: u64) -> error::Result<TargetsBuilder> {
        let mut targets = SynapseTargets::new(shape);
        let heads: u64 = targets.used_bytes();
        if heads > limit {
            return Err(section_past(heads, limit).into());
        }
        let expected: u64 = new_section_bytes(shape).min(limit);
        targets
            .bytes
            .reserve_exact(SynapseTargets::index(expected - heads));
        Ok(TargetsBuilder {
            targets,
            tails: (0..shape.nodes)
                .map(|record| HEADS_START + LINK_BYTES * record)
                .collect(),
            limit,
        })
    }

    /// Adds `source` and the synapse `index` to the end of the list of node `record` of the
    /// file, as [`SynapseTargets::append`] does. An error when the section would pass its limit.
    ///
    /// # Panics
    ///
    /// If `record` isn't a node of the file.
    pub fn append(&mut self, record: u64, source: &Position, index: u32) -> error::Result<()> {
        let slot: usize = SynapseTargets::index(record);
        assert!(
            slot < self.tails.len(),
            "record {record} is past the file's {} nodes",
            self.tails.len()
        );
        let used: u64 = self.targets.used_bytes();
        let grown: u64 = used + layout::entry_bytes(self.targets.dimensions);
        if grown > self.limit {
            return Err(section_past(grown, self.limit).into());
        }
        // Grown by doubling, never past the limit.
        let bytes: &mut Vec<u8> = &mut self.targets.bytes;
        if bytes.capacity() < SynapseTargets::index(grown) {
            let more: u64 = used.max(grown - used).min(self.limit - used);
            bytes.reserve_exact(SynapseTargets::index(more));
        }
        let linked: Linked = self
            .targets
            .append_at(self.tails[slot], record, source, index);
        self.tails[slot] = linked.entry + self.targets.next_offset();
        Ok(())
    }

    /// The section built.
    #[must_use]
    pub fn finish(self) -> SynapseTargets {
        self.targets
    }
}

/// The error of a new file's section that would grow to `bytes`, past the `limit` the RAM
/// budget leaves it.
fn section_past(bytes: u64, limit: u64) -> String {
    format!(
        "the synapseTarget section of the new file grows to {bytes} bytes, past the {limit} the \
         RAM budget leaves it once its chunks are planned (pass --ram-budget, or split the \
         network into more shards with --shard)"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::synapse_target::testing;

    #[test]
    fn the_builder_gives_the_bytes_of_appends_in_the_same_order() {
        let mut builder = TargetsBuilder::try_new(testing::shape(), u64::MAX).unwrap();
        for (source, to, index) in [
            (3, 0, 0),
            (1, 2, 0),
            (4, 0, 1),
            (2, 0, 0),
            (0, 4, 1),
            (3, 2, 1),
        ] {
            builder.append(to, &testing::pos(source), index).unwrap();
        }
        let targets = builder.finish();
        assert_eq!(targets, testing::built());
        assert!(SynapseTargets::from_bytes(testing::shape(), targets.as_bytes().to_vec()).is_ok());
    }

    #[test]
    #[should_panic(expected = "record 5 is past the file's 5 nodes")]
    fn the_builder_refuses_a_record_past_the_file() {
        let _ = TargetsBuilder::try_new(testing::shape(), u64::MAX)
            .unwrap()
            .append(5, &testing::pos(0), 0);
    }

    #[test]
    fn the_builder_grows_to_its_limit_and_no_further() {
        // A whole network of 5 nodes of 2 synapses: 48 bytes of heads and 10 entries of 14.
        assert_eq!(new_section_bytes(testing::shape()), 48 + 10 * 14);
        let mut whole = TargetsBuilder::try_new(testing::shape(), 188).unwrap();
        assert_eq!(whole.targets.bytes.capacity(), 188, "made at once");
        for synapse in 0..10u32 {
            whole
                .append(0, &testing::pos(synapse / 2), synapse % 2)
                .unwrap();
        }
        assert_eq!(whole.targets.bytes.capacity(), 188, "never grown");
        // A part's share is made at once; past it the section grows as it goes, to its limit
        // and no further.
        let part = testing::small_file();
        assert_eq!(new_section_bytes(part), 32 + 6 * 14);
        let mut builder = TargetsBuilder::try_new(part, 32 + 3 * 14).unwrap();
        assert_eq!(
            builder.targets.bytes.capacity(),
            74,
            "its share, short of its limit"
        );
        let mut growing = TargetsBuilder::try_new(part, 1000).unwrap();
        for synapse in 0..10 {
            growing
                .append(1, &testing::pos(synapse % 5), synapse / 5)
                .unwrap();
            assert!(growing.targets.bytes.capacity() <= 1000);
        }
        for synapse in 0..3 {
            builder.append(1, &testing::pos(synapse), 0).unwrap();
            assert!(builder.targets.bytes.capacity() <= 74);
        }
        let message = builder
            .append(1, &testing::pos(3), 0)
            .unwrap_err()
            .to_string();
        assert_eq!(
            message,
            "the synapseTarget section of the new file grows to 88 bytes, past the 74 the RAM \
             budget leaves it once its chunks are planned (pass --ram-budget, or split the \
             network into more shards with --shard)"
        );
        assert!(
            TargetsBuilder::try_new(part, 31).is_err(),
            "not even the heads"
        );
    }
}
