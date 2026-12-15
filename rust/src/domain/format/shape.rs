//! The shape of a graph file: its space, edges per node, shard and model, and where each
//! section starts and how long it is.

use crate::domain::format::dimensions::Dimensions;
use crate::domain::format::format_error::FormatError;
use crate::domain::format::layout::{HEADER_BYTES, INBOX_VALUE_BYTES, MAX_CHANNELS, NODE_BYTES};
use std::ops::Range;

use crate::domain::format::shard::Shard;
use crate::platform::error;

/// The space of a graph's nodes, its edge count, and the file layout they imply.
///
/// Construction checks that the whole file length fits in `u64`, so the size methods use plain
/// arithmetic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// Size of each dimension of the space the nodes live in.
    pub dimensions: Dimensions,
    /// Number of nodes in the file: all of the space, or the shard's part of it.
    pub nodes: u64,
    /// Number of edges per node.
    pub edges_per_node: u64,
    /// Which part of the network the file holds.
    pub shard: Shard,
    /// The node of the space that the file's first record is.
    pub first_node: u64,
    /// Identifies the network: the same in every shard of it.
    pub network: u64,
    /// Inbox values per node, 1 to [`MAX_CHANNELS`]: the model's `CHANNELS`.
    pub channels: u32,
    /// Hash of the source of the model the file was created with.
    pub model: u64,
    /// Hash of the sources of the set-up files the file was created with, 0 without any.
    pub setup: u64,
}

impl Shape {
    /// The shape of a whole network in one file, with network id 0. See
    /// [`Shape::try_new_shard`].
    #[cfg(test)]
    pub fn try_new(dimensions: Dimensions, edges_per_node: u64) -> error::Result<Shape> {
        Shape::try_new_shard(dimensions, edges_per_node, Shard::WHOLE, 0)
    }

    /// The shape of `shard` in the equal split of the space ([`Shard::nodes`]). See
    /// [`Shape::try_new_part`].
    pub fn try_new_shard(
        dimensions: Dimensions,
        edges_per_node: u64,
        shard: Shard,
        network: u64,
    ) -> error::Result<Shape> {
        let range = shard.nodes(dimensions.node_count());
        Shape::try_new_part(dimensions, edges_per_node, shard, range, network)
    }

    /// The shape of the file of `shard` that holds the nodes `range` of the space. Validates the
    /// counts: `edges_per_node` must be at least 1, the shard must be able to hold the range
    /// ([`Shard::fits`]: at least one node, and one left for every other shard), and the file
    /// length must fit in `u64`.
    pub fn try_new_part(
        dimensions: Dimensions,
        edges_per_node: u64,
        shard: Shard,
        range: Range<u64>,
        network: u64,
    ) -> error::Result<Shape> {
        if edges_per_node == 0 {
            return Err(FormatError::ZeroCount.into());
        }
        if range.start >= range.end {
            return Err(format!(
                "shard {shard} of a space of {} nodes would be empty: use at most one shard per \
                 node",
                dimensions.node_count()
            )
            .into());
        }
        if !shard.fits(&range, dimensions.node_count()) {
            return Err(format!(
                "shard {shard} can't hold nodes {}..{} of a space of {} nodes: the shards of a \
                 network follow each other from node 0 to the end of the space, and each holds \
                 at least one node",
                range.start,
                range.end,
                dimensions.node_count()
            )
            .into());
        }
        let nodes = range.end - range.start;
        let total: Option<u64> = nodes.checked_mul(edges_per_node).and_then(|edges| {
            let edge_bytes = edges.checked_mul(dimensions.edge_bytes())?;
            let node_bytes = nodes.checked_mul(NODE_BYTES)?;
            // Room for the inboxes of any model, so `with_model` can't overflow.
            let inbox_bytes = nodes.checked_mul(u64::from(MAX_CHANNELS) * INBOX_VALUE_BYTES)?;
            edge_bytes
                .checked_add(node_bytes)?
                .checked_add(inbox_bytes)?
                .checked_add(HEADER_BYTES)
        });
        if total.is_none() {
            return Err(format!(
                "graph too large: {nodes} nodes × {edges_per_node} edges per node overflows \
                 64-bit sizes"
            )
            .into());
        }
        // A synapse's index in the space (`synapse_target::OwnMove`) is a u64.
        if dimensions
            .node_count()
            .checked_mul(edges_per_node)
            .is_none()
        {
            return Err(format!(
                "network too large: {} nodes × {edges_per_node} edges per node overflows 64-bit \
                 synapse indices",
                dimensions.node_count()
            )
            .into());
        }
        Ok(Shape {
            dimensions,
            nodes,
            edges_per_node,
            shard,
            first_node: range.start,
            network,
            channels: 1,
            model: 0,
            setup: 0,
        })
    }

    /// The same shape for a file created with set-up files whose sources hash to `setup`.
    #[must_use]
    pub fn with_setup(self, setup: u64) -> Shape {
        Shape { setup, ..self }
    }

    /// The same shape for a model with `channels` inbox values per node, whose source hashes to
    /// `model`.
    pub fn with_model(self, channels: u32, model: u64) -> error::Result<Shape> {
        if channels == 0 || channels > MAX_CHANNELS {
            return Err(FormatError::BadChannels(channels).into());
        }
        Ok(Shape {
            channels,
            model,
            ..self
        })
    }

    /// Size of the node section in bytes.
    #[must_use]
    pub fn node_section_bytes(&self) -> u64 {
        self.nodes * NODE_BYTES
    }

    /// Edge records in the file: `edges_per_node` for each node.
    #[must_use]
    pub fn edge_count(&self) -> u64 {
        self.nodes * self.edges_per_node
    }

    /// Size of the edge section in bytes.
    #[must_use]
    pub fn edge_section_bytes(&self) -> u64 {
        self.nodes * self.edges_per_node * self.edge_bytes()
    }

    /// Size of one edge record in bytes; see [`Dimensions::edge_bytes`].
    #[must_use]
    pub fn edge_bytes(&self) -> u64 {
        self.dimensions.edge_bytes()
    }

    /// Size of the inbox section in bytes: `channels` values per node.
    #[must_use]
    pub fn inbox_section_bytes(&self) -> u64 {
        self.nodes * u64::from(self.channels) * INBOX_VALUE_BYTES
    }

    /// Combined size of the node and edge sections in bytes: what a pass over the chunks moves.
    #[must_use]
    pub fn total_bytes(&self) -> u64 {
        self.node_section_bytes() + self.edge_section_bytes()
    }

    /// Offset of the inbox section from the start of the file.
    #[must_use]
    pub fn inbox_section_offset(&self) -> u64 {
        self.edge_section_offset() + self.edge_section_bytes()
    }

    /// Offset of the edge section from the start of the file.
    #[must_use]
    pub fn edge_section_offset(&self) -> u64 {
        HEADER_BYTES + self.node_section_bytes()
    }

    /// Length in bytes of the header and the node, edge and inbox sections: all of a file but
    /// its `synapseTarget` section, whose length the header holds.
    #[must_use]
    pub fn fixed_len(&self) -> u64 {
        HEADER_BYTES + self.total_bytes() + self.inbox_section_bytes()
    }

    /// Offset of the `synapseTarget` section, the last one, from the start of the file.
    #[must_use]
    pub fn target_section_offset(&self) -> u64 {
        self.fixed_len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::format::testing;

    #[test]
    fn shape_sizes() {
        let shape = Shape::try_new(testing::space(), 3).unwrap();
        assert_eq!(shape.nodes, 1001);
        assert_eq!(shape.node_section_bytes(), 17_017);
        assert_eq!(shape.edge_bytes(), 12);
        assert_eq!(shape.edge_section_bytes(), 36_036);
        assert_eq!(shape.edge_section_offset(), 360 + 17_017);
        assert_eq!(shape.inbox_section_offset(), 360 + 17_017 + 36_036);
        // One channel: an i32 per node.
        assert_eq!(shape.fixed_len(), 360 + 17_017 + 36_036 + 4_004);
        let wide = shape.with_model(3, 7).unwrap();
        assert_eq!(wide.fixed_len(), 360 + 17_017 + 36_036 + 12_012);
        assert!(shape.with_model(0, 7).is_err() && shape.with_model(17, 7).is_err());
    }

    #[test]
    fn shape_rejects_zero_edges_and_overflow() {
        assert!(Shape::try_new(testing::space(), 0).is_err());
        let huge = Dimensions::try_new(&[65_536, 65_536, 65_536, 65_535]).unwrap();
        let err = Shape::try_new(huge, 2).unwrap_err().to_string();
        assert!(err.contains("graph too large"), "{err}");
        // A shard whose own synapses fit, of a network whose synapses don't have u64 indices.
        let many = Dimensions::try_new(&[2; 63]).unwrap();
        let shard = Shard::try_new(0, u32::MAX).unwrap();
        let err = Shape::try_new_shard(many, 4, shard, 1)
            .unwrap_err()
            .to_string();
        assert!(err.contains("overflows 64-bit synapse indices"), "{err}");
        assert!(Shape::try_new_shard(many, 1, shard, 1).is_ok());
    }
}
