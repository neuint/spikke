//! The sizes and offsets of the file: of the header, of a node and an edge record, and of an
//! inbox value.

/// Size of the file header in bytes.
pub const HEADER_BYTES: u64 = 360;

/// The most dimensions a space can have: a space of fewer than 2^64 nodes has at most 63
/// dimensions of 2 or more points, and the header has room for one more.
pub const MAX_DIMENSIONS: usize = 64;

/// Largest size of one dimension: coordinates are stored as `u16`.
pub const MAX_DIMENSION_SIZE: u32 = 1 << 16;

/// Size of one coordinate in bytes.
pub const COORDINATE_BYTES: u64 = 2;

/// Size of a node's version, the first byte of its record: which kind of node it is, set when
/// the file is created (0, or what a set-up file gave it) and never written by a tick.
pub const NODE_VERSION_BYTES: u64 = 1;

/// Size of a node's info, after its version.
pub const NODE_INFO_BYTES: u64 = 16;

/// Size of one node record in bytes: version and info.
pub const NODE_BYTES: u64 = NODE_VERSION_BYTES + NODE_INFO_BYTES;

/// Size of an edge's version, the first byte of its record: like a node's.
pub const EDGE_VERSION_BYTES: u64 = 1;

/// Size of an edge's info, after its "to".
pub const EDGE_INFO_BYTES: u64 = 5;

/// Size of the largest edge record in bytes, that of a space that uses every dimension.
#[cfg(test)]
pub const MAX_EDGE_BYTES: u64 =
    EDGE_VERSION_BYTES + MAX_DIMENSIONS as u64 * COORDINATE_BYTES + EDGE_INFO_BYTES;

pub(super) const MAGIC: &[u8; 8] = b"SPIKKEGR";

pub(super) const VERSION: u32 = 9;

pub(super) const HEADER_LEN: usize = HEADER_BYTES as usize;

pub(super) const STATUS_COMPLETE: u32 = 0;

pub(super) const STATUS_WRITING: u32 = 1;

/// Offset in the header of the number of dimensions the space uses.
pub(super) const DIMENSION_COUNT_OFFSET: usize = 40;

/// Offset of the dimension sizes in the header: [`MAX_DIMENSIONS`] of them.
pub(super) const DIMENSIONS_OFFSET: usize = 104;

/// Byte offset in the header of the hash of the set-up files.
pub(super) const SETUP_OFFSET: usize = 44;

/// Byte offset in the header of the length of the `synapseTarget` section, a `u64`.
pub const TARGETS_OFFSET: usize = 52;

/// Offset of the shard index in the header; the shard count follows it.
pub(super) const SHARD_OFFSET: usize = 60;

/// Offset of the network id in the header.
pub(super) const NETWORK_OFFSET: usize = 72;

/// Byte offset in the header of the number of ticks run so far, a `u64`.
pub const TICK_OFFSET: usize = 80;

/// Byte offset in the header of the channel count.
pub(super) const CHANNELS_OFFSET: usize = 68;

/// Byte offset in the header of the file's first node, its index in the space, a `u64`.
pub(super) const FIRST_NODE_OFFSET: usize = 88;

/// Byte offset in the header of the model's hash.
pub(super) const MODEL_OFFSET: usize = 96;

/// Bytes of one inbox value, an `i32`.
pub const INBOX_VALUE_BYTES: u64 = 4;

/// Most inbox values a model may give a node.
pub const MAX_CHANNELS: u32 = 16;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_sizes_follow_the_layout() {
        assert_eq!(NODE_BYTES, 17);
        assert_eq!(MAX_EDGE_BYTES, 134);
    }
}
