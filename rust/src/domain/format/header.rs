//! The 360-byte header: encoding, decoding and validation against the length of the file.

use crate::domain::format::dimensions::Dimensions;
use crate::domain::format::format_error::FormatError;
use crate::domain::format::layout::{
    CHANNELS_OFFSET, DIMENSION_COUNT_OFFSET, DIMENSIONS_OFFSET, FIRST_NODE_OFFSET, HEADER_LEN,
    MAGIC, MAX_DIMENSIONS, MODEL_OFFSET, NETWORK_OFFSET, NODE_BYTES, SETUP_OFFSET, SHARD_OFFSET,
    STATUS_COMPLETE, STATUS_WRITING, TARGETS_OFFSET, TICK_OFFSET, VERSION,
};
use crate::domain::format::shape::Shape;
use crate::domain::format::shard::Shard;
use crate::domain::synapse_target::{entry_bytes, heads_bytes};

/// Whether a file's contents are complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// The file holds a fully written graph.
    Complete,
    /// A write is in progress, or was interrupted.
    Writing,
}

/// The decoded file header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// Graph space and counts.
    pub shape: Shape,
    /// Write status.
    pub status: Status,
    /// Ticks run so far.
    pub tick: u64,
    /// Length in bytes of the `synapseTarget` section: the heads and whole entries.
    pub targets: u64,
}

impl Header {
    /// Total file length in bytes the header implies, the section included.
    #[must_use]
    pub fn file_len(&self) -> u64 {
        self.shape.fixed_len().saturating_add(self.targets)
    }

    /// Serializes the header into its on-disk form.
    #[must_use]
    pub fn encode(&self) -> [u8; HEADER_LEN] {
        let status: u32 = match self.status {
            Status::Complete => STATUS_COMPLETE,
            Status::Writing => STATUS_WRITING,
        };
        let mut bytes = [0u8; HEADER_LEN];
        bytes[0..8].copy_from_slice(MAGIC);
        bytes[8..12].copy_from_slice(&VERSION.to_le_bytes());
        bytes[12..16].copy_from_slice(&status.to_le_bytes());
        bytes[16..24].copy_from_slice(&self.shape.nodes.to_le_bytes());
        bytes[24..32].copy_from_slice(&self.shape.edges_per_node.to_le_bytes());
        bytes[32..36].copy_from_slice(&(NODE_BYTES as u32).to_le_bytes());
        bytes[36..40].copy_from_slice(&(self.shape.edge_bytes() as u32).to_le_bytes());
        bytes[DIMENSION_COUNT_OFFSET..DIMENSION_COUNT_OFFSET + 4]
            .copy_from_slice(&(self.shape.dimensions.count() as u32).to_le_bytes());
        for (k, size) in self.shape.dimensions.sizes().iter().enumerate() {
            let at = DIMENSIONS_OFFSET + 4 * k;
            bytes[at..at + 4].copy_from_slice(&size.to_le_bytes());
        }
        let shard = self.shape.shard;
        bytes[SHARD_OFFSET..SHARD_OFFSET + 4].copy_from_slice(&shard.index().to_le_bytes());
        bytes[SHARD_OFFSET + 4..SHARD_OFFSET + 8].copy_from_slice(&shard.count().to_le_bytes());
        bytes[NETWORK_OFFSET..NETWORK_OFFSET + 8]
            .copy_from_slice(&self.shape.network.to_le_bytes());
        bytes[TICK_OFFSET..TICK_OFFSET + 8].copy_from_slice(&self.tick.to_le_bytes());
        bytes[FIRST_NODE_OFFSET..FIRST_NODE_OFFSET + 8]
            .copy_from_slice(&self.shape.first_node.to_le_bytes());
        bytes[CHANNELS_OFFSET..CHANNELS_OFFSET + 4]
            .copy_from_slice(&self.shape.channels.to_le_bytes());
        bytes[MODEL_OFFSET..MODEL_OFFSET + 8].copy_from_slice(&self.shape.model.to_le_bytes());
        bytes[SETUP_OFFSET..SETUP_OFFSET + 8].copy_from_slice(&self.shape.setup.to_le_bytes());
        bytes[TARGETS_OFFSET..TARGETS_OFFSET + 8].copy_from_slice(&self.targets.to_le_bytes());
        bytes
    }

    /// Parses and validates a header read from a file of `file_len` bytes.
    ///
    /// Checks, in order: magic, version, status value, counts, dimensions, record sizes, shard,
    /// the run of nodes, file length. A header
    /// with status `Writing` is reported as [`FormatError::Interrupted`], so a successfully
    /// decoded header is always [`Status::Complete`].
    pub fn decode(bytes: &[u8; HEADER_LEN], file_len: u64) -> Result<Header, FormatError> {
        let header = Header::decode_any_status(bytes, file_len)?;
        if header.status == Status::Writing {
            return Err(FormatError::Interrupted);
        }
        Ok(header)
    }

    /// Decodes a header like [`Header::decode`], but also one with status `Writing`: for
    /// `spikke sync`, which replaces what an interrupted write left.
    pub fn decode_any_status(
        bytes: &[u8; HEADER_LEN],
        file_len: u64,
    ) -> Result<Header, FormatError> {
        if &bytes[0..8] != MAGIC {
            return Err(FormatError::NotSpikke);
        }
        let version: u32 = read_u32(bytes, 8);
        if version != VERSION {
            return Err(FormatError::UnknownVersion(version));
        }
        let status: u32 = read_u32(bytes, 12);
        if status != STATUS_COMPLETE && status != STATUS_WRITING {
            return Err(FormatError::UnknownStatus(status));
        }
        let node: u32 = read_u32(bytes, 32);
        let edge: u32 = read_u32(bytes, 36);
        let nodes: u64 = read_u64(bytes, 16);
        let edges_per_node: u64 = read_u64(bytes, 24);
        if nodes == 0 || edges_per_node == 0 {
            return Err(FormatError::ZeroCount);
        }
        let sizes: Vec<u32> = (0..MAX_DIMENSIONS)
            .map(|k| read_u32(bytes, DIMENSIONS_OFFSET + 4 * k))
            .collect();
        let Ok(dimensions) = Dimensions::try_new(&sizes) else {
            return Err(FormatError::BadDimensions { nodes });
        };
        // The count says what the sizes say already: a file where they differ was damaged.
        if u64::from(read_u32(bytes, DIMENSION_COUNT_OFFSET)) != dimensions.count() {
            return Err(FormatError::BadDimensions { nodes });
        }
        // An edge stores a coordinate for each dimension the space uses, so its size follows from
        // the dimensions.
        if u64::from(node) != NODE_BYTES || u64::from(edge) != dimensions.edge_bytes() {
            return Err(FormatError::BadRecordSizes {
                node,
                edge,
                expected_edge: dimensions.edge_bytes() as u32,
            });
        }
        let index: u32 = read_u32(bytes, SHARD_OFFSET);
        let count: u32 = read_u32(bytes, SHARD_OFFSET + 4);
        let Ok(shard) = Shard::try_new(index, count) else {
            return Err(FormatError::BadShard { index, count });
        };
        let first: u64 = read_u64(bytes, FIRST_NODE_OFFSET);
        let range = match first.checked_add(nodes) {
            Some(end) if shard.fits(&(first..end), dimensions.node_count()) => first..end,
            // A whole network from node 0: the sizes don't make the count.
            _ if shard == Shard::WHOLE && first == 0 => {
                return Err(FormatError::BadDimensions { nodes });
            }
            _ => return Err(FormatError::BadRange { first, nodes }),
        };
        let network: u64 = read_u64(bytes, NETWORK_OFFSET);
        // Counts whose file length overflows `u64` can never match a real file, so they are
        // reported as a length mismatch against the largest representable length.
        let part = Shape::try_new_part(dimensions, edges_per_node, shard, range, network);
        let Ok(shape) = part else {
            return Err(FormatError::LengthMismatch {
                expected: u64::MAX,
                actual: file_len,
            });
        };
        let channels: u32 = read_u32(bytes, CHANNELS_OFFSET);
        let Ok(shape) = shape.with_model(channels, read_u64(bytes, MODEL_OFFSET)) else {
            return Err(FormatError::BadChannels(channels));
        };
        let shape = shape.with_setup(read_u64(bytes, SETUP_OFFSET));
        // The section is the heads and any number of whole entries.
        let targets: u64 = read_u64(bytes, TARGETS_OFFSET);
        let heads: u64 = heads_bytes(shape.nodes);
        if targets < heads || !(targets - heads).is_multiple_of(entry_bytes(shape.dimensions)) {
            return Err(FormatError::BadTargets { bytes: targets });
        }
        let header = Header {
            shape,
            status: Status::Complete,
            tick: 0,
            targets,
        };
        if file_len != header.file_len() {
            return Err(FormatError::LengthMismatch {
                expected: header.file_len(),
                actual: file_len,
            });
        }
        Ok(Header {
            shape,
            targets,
            status: if status == STATUS_WRITING {
                Status::Writing
            } else {
                Status::Complete
            },
            tick: read_u64(bytes, TICK_OFFSET),
        })
    }
}

fn read_u32(bytes: &[u8; HEADER_LEN], offset: usize) -> u32 {
    let field: [u8; 4] = bytes[offset..offset + 4]
        .try_into()
        .expect("slice is exactly 4 bytes");
    u32::from_le_bytes(field)
}

fn read_u64(bytes: &[u8; HEADER_LEN], offset: usize) -> u64 {
    let field: [u8; 8] = bytes[offset..offset + 8]
        .try_into()
        .expect("slice is exactly 8 bytes");
    u64::from_le_bytes(field)
}

#[cfg(test)]
mod refusal_tests;

#[cfg(test)]
mod tests;
