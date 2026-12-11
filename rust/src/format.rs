//! On-disk graph file format, version 3.
//!
//! A file is an 80-byte header followed by the node section and the edge section, back to back
//! with no padding. All integers are little-endian.
//!
//! Header layout:
//!
//! | Bytes   | Field                                     |
//! |---------|-------------------------------------------|
//! | 0..8    | magic `SPIKKEGR`                          |
//! | 8..12   | version (`3`)                             |
//! | 12..16  | status (`0` complete, `1` being written)  |
//! | 16..24  | node count of this file                   |
//! | 24..32  | edges per node                            |
//! | 32..36  | node record size (17)                     |
//! | 36..40  | edge record size (16)                     |
//! | 40..60  | size of each of the 5 dimensions, `u32`   |
//! | 60..64  | shard index                               |
//! | 64..68  | shard count                               |
//! | 68..72  | zero                                      |
//! | 72..80  | network id                                |
//!
//! A file holds one part (shard) of a network: shard `k` of `n` holds the nodes
//! `total · k / n .. total · (k + 1) / n` of the space, where `total` is the product of the
//! dimension sizes. A whole network in one file is shard 0 of 1. Files with the same network id
//! are parts of the same network.
//!
//! Nodes live in a space of [`DIMENSIONS`] dimensions: node `i` is at the position whose
//! coordinates are the digits of `i` in mixed radix, dimension 0 the least significant (see
//! [`Dimensions::position`]). The file's record `r` is node `first + r`, `first` being the shard's
//! first node, and edge `j` of that node is record `r · edges_per_node + j` of the edge section. Neither record stores where it is: a node's position and an edge's source node
//! ("from") follow from their indices.
//!
//! | Record | Bytes  | Field                                                       |
//! |--------|--------|-------------------------------------------------------------|
//! | node   | 0      | version                                                     |
//! | node   | 1..17  | info                                                        |
//! | edge   | 0      | version                                                     |
//! | edge   | 1..11  | "to": position of the node it leads to, a `u16` per dimension |
//! | edge   | 11..16 | info                                                        |

use std::error::Error;
use std::fmt;
use std::ops::Range;
use std::str::FromStr;

use crate::gpu;

/// Size of the file header in bytes.
pub const HEADER_BYTES: u64 = 80;
/// Number of dimensions of the space the nodes live in.
pub const DIMENSIONS: usize = 5;
/// Largest size of one dimension: coordinates are stored as `u16`.
pub const MAX_DIMENSION_SIZE: u32 = 1 << 16;
/// Size of one coordinate in bytes.
pub const COORDINATE_BYTES: u64 = 2;
/// Size of a stored position in bytes: a `u16` per dimension.
pub const POSITION_BYTES: u64 = DIMENSIONS as u64 * COORDINATE_BYTES;
/// Size of a node's version counter, the first byte of its record.
pub const NODE_VERSION_BYTES: u64 = 1;
/// Size of a node's info, after its version.
pub const NODE_INFO_BYTES: u64 = 16;
/// Size of one node record in bytes: version and info.
pub const NODE_BYTES: u64 = NODE_VERSION_BYTES + NODE_INFO_BYTES;
/// Size of an edge's version counter, the first byte of its record.
pub const EDGE_VERSION_BYTES: u64 = 1;
/// Size of an edge's "to", the position of the node it leads to, after its version.
pub const EDGE_TO_BYTES: u64 = POSITION_BYTES;
/// Size of an edge's info, after its "to".
pub const EDGE_INFO_BYTES: u64 = 5;
/// Size of one edge record in bytes: version, "to" and info.
pub const EDGE_BYTES: u64 = EDGE_VERSION_BYTES + EDGE_TO_BYTES + EDGE_INFO_BYTES;

const MAGIC: &[u8; 8] = b"SPIKKEGR";
const VERSION: u32 = 3;
const HEADER_LEN: usize = HEADER_BYTES as usize;
const STATUS_COMPLETE: u32 = 0;
const STATUS_WRITING: u32 = 1;
/// Offset of the dimension sizes in the header.
const DIMENSIONS_OFFSET: usize = 40;
/// Offset of the shard index in the header; the shard count follows it.
const SHARD_OFFSET: usize = 60;
/// Offset of the network id in the header.
const NETWORK_OFFSET: usize = 72;

/// A point of the space: one coordinate per dimension, dimension 0 first.
pub type Position = [u32; DIMENSIONS];

/// Size of each dimension of the space the nodes live in.
///
/// Construction checks that every size is in `1..=MAX_DIMENSION_SIZE` and that the node count
/// fits in `u64`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dimensions {
    sizes: [u32; DIMENSIONS],
}

impl Dimensions {
    /// Validates up to [`DIMENSIONS`] sizes, dimension 0 first; missing dimensions get size 1.
    pub fn try_new(sizes: &[u32]) -> gpu::Result<Dimensions> {
        if sizes.is_empty() || sizes.len() > DIMENSIONS {
            return Err(format!(
                "a space has 1 to {DIMENSIONS} dimensions, got {}",
                sizes.len()
            )
            .into());
        }
        let mut all = [1; DIMENSIONS];
        all[..sizes.len()].copy_from_slice(sizes);
        if let Some(bad) = all
            .iter()
            .find(|&&size| size == 0 || size > MAX_DIMENSION_SIZE)
        {
            return Err(format!(
                "dimension size {bad} is outside 1..={MAX_DIMENSION_SIZE} (coordinates are 16-bit)"
            )
            .into());
        }
        let count: Option<u64> = all
            .iter()
            .try_fold(1u64, |count, &size| count.checked_mul(u64::from(size)));
        if count.is_none() {
            return Err(format!("graph too large: a {sizes:?} space has over 2^64 nodes").into());
        }
        Ok(Dimensions { sizes: all })
    }

    /// Size of each dimension, dimension 0 first.
    #[must_use]
    pub fn sizes(&self) -> [u32; DIMENSIONS] {
        self.sizes
    }

    /// The sizes without trailing dimensions of size 1: what the user gave as `SPACE`. At least
    /// one size.
    #[must_use]
    pub fn used_sizes(&self) -> &[u32] {
        let used = self
            .sizes
            .iter()
            .rposition(|&size| size != 1)
            .map_or(1, |last| last + 1);
        &self.sizes[..used]
    }

    /// Number of nodes in the space: the product of the sizes.
    #[must_use]
    pub fn node_count(&self) -> u64 {
        self.sizes.iter().map(|&size| u64::from(size)).product()
    }

    /// Position of node `index`: its digits in mixed radix, dimension 0 the least significant.
    ///
    /// # Panics
    ///
    /// If `index` is not below [`Dimensions::node_count`].
    #[must_use]
    pub fn position(&self, index: u64) -> Position {
        assert!(
            index < self.node_count(),
            "node {index} is outside a space of {} nodes",
            self.node_count()
        );
        let mut rest = index;
        let mut position = [0; DIMENSIONS];
        for (coordinate, &size) in position.iter_mut().zip(&self.sizes) {
            *coordinate = (rest % u64::from(size)) as u32;
            rest /= u64::from(size);
        }
        position
    }
}

/// Parses sizes separated by `x`, dimension 0 first: `1000` or `64x64x16`.
impl FromStr for Dimensions {
    type Err = Box<dyn Error>;

    fn from_str(text: &str) -> gpu::Result<Dimensions> {
        let mut sizes: Vec<u32> = Vec::new();
        for part in text.split(['x', 'X']) {
            let size: u32 = part.parse().map_err(|_| {
                format!(
                    "a space is 1 to {DIMENSIONS} sizes joined by 'x', like 1000 or 64x64x16, got \
                     '{text}'"
                )
            })?;
            sizes.push(size);
        }
        Dimensions::try_new(&sizes)
    }
}

/// Formats as the sizes joined by `x`, without trailing dimensions of size 1: `64x64x16`.
impl fmt::Display for Dimensions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (k, size) in self.used_sizes().iter().enumerate() {
            if k > 0 {
                write!(f, "x")?;
            }
            write!(f, "{size}")?;
        }
        Ok(())
    }
}

/// Decodes a position stored as one little-endian `u16` per dimension, as in an edge's "to".
///
/// # Panics
///
/// If `bytes` is shorter than [`POSITION_BYTES`].
#[cfg(test)]
#[must_use]
pub fn decode_position(bytes: &[u8]) -> Position {
    assert!(
        bytes.len() as u64 >= POSITION_BYTES,
        "a position takes {POSITION_BYTES} bytes, got {}",
        bytes.len()
    );
    let mut position = [0; DIMENSIONS];
    for (coordinate, pair) in position.iter_mut().zip(bytes.chunks_exact(2)) {
        *coordinate = u32::from(u16::from_le_bytes([pair[0], pair[1]]));
    }
    position
}

/// Encodes `position` as one little-endian `u16` per dimension into `bytes`.
///
/// # Panics
///
/// If `bytes` is shorter than [`POSITION_BYTES`] or a coordinate exceeds `u16`.
#[cfg(test)]
pub fn encode_position(position: &Position, bytes: &mut [u8]) {
    assert!(
        bytes.len() as u64 >= POSITION_BYTES,
        "a position takes {POSITION_BYTES} bytes, got {}",
        bytes.len()
    );
    for (&coordinate, pair) in position.iter().zip(bytes.chunks_exact_mut(2)) {
        let coordinate = u16::try_from(coordinate).expect("coordinates are below 65 536");
        pair.copy_from_slice(&coordinate.to_le_bytes());
    }
}

/// Which part of a network a file holds: shard `index` of `count` equal parts, each a run of
/// consecutive nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shard {
    index: u32,
    count: u32,
}

impl Shard {
    /// The whole network in one file: shard 0 of 1.
    pub const WHOLE: Shard = Shard { index: 0, count: 1 };

    /// Shard `index` of `count`; `index` must be below `count`.
    pub fn try_new(index: u32, count: u32) -> gpu::Result<Shard> {
        if index >= count {
            return Err(format!(
                "shard {index} of {count}: shards are numbered from 0, so the last of {count} is \
                 {}",
                count.saturating_sub(1)
            )
            .into());
        }
        Ok(Shard { index, count })
    }

    /// This shard's number, from 0.
    #[must_use]
    pub fn index(&self) -> u32 {
        self.index
    }

    /// How many shards the network is split into.
    #[must_use]
    pub fn count(&self) -> u32 {
        self.count
    }

    /// The nodes this shard holds, out of the `total` nodes of the space. The shards of a
    /// network cover the space without gaps or overlap, and differ in size by at most one node.
    #[must_use]
    pub fn nodes(&self, total: u64) -> Range<u64> {
        let boundary = |k: u32| -> u64 {
            let nodes = u128::from(total) * u128::from(k) / u128::from(self.count);
            u64::try_from(nodes).expect("at most `total`, which fits in u64")
        };
        boundary(self.index)..boundary(self.index + 1)
    }
}

/// Parses `K/N`: shard `K` of `N`, numbered from 0.
impl FromStr for Shard {
    type Err = Box<dyn Error>;

    fn from_str(text: &str) -> gpu::Result<Shard> {
        let parts: Option<(u32, u32)> = text
            .split_once('/')
            .and_then(|(index, count)| Some((index.parse().ok()?, count.parse().ok()?)));
        let Some((index, count)) = parts else {
            return Err(format!(
                "a shard is K/N, part K of N numbered from 0, like 0/2 and 1/2, got '{text}'"
            )
            .into());
        };
        Shard::try_new(index, count)
    }
}

/// Formats as `K/N`.
impl fmt::Display for Shard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.index, self.count)
    }
}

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
}

impl Shape {
    /// The shape of a whole network in one file, with network id 0. See
    /// [`Shape::try_new_shard`].
    #[cfg(test)]
    pub fn try_new(dimensions: Dimensions, edges_per_node: u64) -> gpu::Result<Shape> {
        Shape::try_new_shard(dimensions, edges_per_node, Shard::WHOLE, 0)
    }

    /// Validates the counts: `edges_per_node` must be at least 1, the shard must hold at least
    /// one node, and the file length must fit in `u64`.
    pub fn try_new_shard(
        dimensions: Dimensions,
        edges_per_node: u64,
        shard: Shard,
        network: u64,
    ) -> gpu::Result<Shape> {
        let range = shard.nodes(dimensions.node_count());
        let nodes = range.end - range.start;
        if edges_per_node == 0 {
            return Err(FormatError::ZeroCount.into());
        }
        if nodes == 0 {
            return Err(format!(
                "shard {shard} of a space of {} nodes would be empty: use at most one shard per \
                 node",
                dimensions.node_count()
            )
            .into());
        }
        let total: Option<u64> = nodes.checked_mul(edges_per_node).and_then(|edges| {
            let edge_bytes = edges.checked_mul(EDGE_BYTES)?;
            let node_bytes = nodes.checked_mul(NODE_BYTES)?;
            edge_bytes
                .checked_add(node_bytes)?
                .checked_add(HEADER_BYTES)
        });
        if total.is_none() {
            return Err(format!(
                "graph too large: {nodes} nodes × {edges_per_node} edges per node overflows \
                 64-bit sizes"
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
        })
    }

    /// Size of the node section in bytes.
    #[must_use]
    pub fn node_section_bytes(&self) -> u64 {
        self.nodes * NODE_BYTES
    }

    /// Size of the edge section in bytes.
    #[must_use]
    pub fn edge_section_bytes(&self) -> u64 {
        self.nodes * self.edges_per_node * EDGE_BYTES
    }

    /// Combined size of both sections in bytes, without the header.
    #[must_use]
    pub fn total_bytes(&self) -> u64 {
        self.node_section_bytes() + self.edge_section_bytes()
    }

    /// Offset of the edge section from the start of the file.
    #[must_use]
    pub fn edge_section_offset(&self) -> u64 {
        HEADER_BYTES + self.node_section_bytes()
    }

    /// Total file length in bytes, header included.
    #[must_use]
    pub fn file_len(&self) -> u64 {
        HEADER_BYTES + self.total_bytes()
    }
}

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
}

impl Header {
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
        bytes[36..40].copy_from_slice(&(EDGE_BYTES as u32).to_le_bytes());
        for (k, size) in self.shape.dimensions.sizes().iter().enumerate() {
            let at = DIMENSIONS_OFFSET + 4 * k;
            bytes[at..at + 4].copy_from_slice(&size.to_le_bytes());
        }
        let shard = self.shape.shard;
        bytes[SHARD_OFFSET..SHARD_OFFSET + 4].copy_from_slice(&shard.index().to_le_bytes());
        bytes[SHARD_OFFSET + 4..SHARD_OFFSET + 8].copy_from_slice(&shard.count().to_le_bytes());
        bytes[NETWORK_OFFSET..NETWORK_OFFSET + 8]
            .copy_from_slice(&self.shape.network.to_le_bytes());
        bytes
    }

    /// Parses and validates a header read from a file of `file_len` bytes.
    ///
    /// Checks, in order: magic, version, status value, record sizes, counts, dimensions, shard,
    /// file length. A header
    /// with status `Writing` is reported as [`FormatError::Interrupted`], so a successfully
    /// decoded header is always [`Status::Complete`].
    pub fn decode(bytes: &[u8; HEADER_LEN], file_len: u64) -> Result<Header, FormatError> {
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
        if u64::from(node) != NODE_BYTES || u64::from(edge) != EDGE_BYTES {
            return Err(FormatError::BadRecordSizes { node, edge });
        }
        let nodes: u64 = read_u64(bytes, 16);
        let edges_per_node: u64 = read_u64(bytes, 24);
        if nodes == 0 || edges_per_node == 0 {
            return Err(FormatError::ZeroCount);
        }
        let sizes: Vec<u32> = (0..DIMENSIONS)
            .map(|k| read_u32(bytes, DIMENSIONS_OFFSET + 4 * k))
            .collect();
        let Ok(dimensions) = Dimensions::try_new(&sizes) else {
            return Err(FormatError::BadDimensions { nodes });
        };
        let index: u32 = read_u32(bytes, SHARD_OFFSET);
        let count: u32 = read_u32(bytes, SHARD_OFFSET + 4);
        let Ok(shard) = Shard::try_new(index, count) else {
            return Err(FormatError::BadShard { index, count });
        };
        let range = shard.nodes(dimensions.node_count());
        if range.end - range.start != nodes {
            return Err(FormatError::BadDimensions { nodes });
        }
        let network: u64 = read_u64(bytes, NETWORK_OFFSET);
        // Counts whose file length overflows `u64` can never match a real file, so they are
        // reported as a length mismatch against the largest representable length.
        let Ok(shape) = Shape::try_new_shard(dimensions, edges_per_node, shard, network) else {
            return Err(FormatError::LengthMismatch {
                expected: u64::MAX,
                actual: file_len,
            });
        };
        if status == STATUS_WRITING {
            return Err(FormatError::Interrupted);
        }
        if file_len != shape.file_len() {
            return Err(FormatError::LengthMismatch {
                expected: shape.file_len(),
                actual: file_len,
            });
        }
        Ok(Header {
            shape,
            status: Status::Complete,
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

/// Why a file header was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatError {
    /// The magic bytes are wrong.
    NotSpikke,
    /// The file version is not supported.
    UnknownVersion(u32),
    /// The status field holds neither `0` nor `1`.
    UnknownStatus(u32),
    /// The record sizes differ from this build's.
    BadRecordSizes {
        /// Node record size found in the file.
        node: u32,
        /// Edge record size found in the file.
        edge: u32,
    },
    /// The node count or edges per node is zero.
    ZeroCount,
    /// The shard index is not below the shard count.
    BadShard {
        /// Shard index found in the file.
        index: u32,
        /// Shard count found in the file.
        count: u32,
    },
    /// The dimension sizes are out of range, or their space (or the shard's part of it) doesn't
    /// hold the node count.
    BadDimensions {
        /// Node count found in the file.
        nodes: u64,
    },
    /// The file length disagrees with the header's counts.
    LengthMismatch {
        /// Length implied by the header.
        expected: u64,
        /// Actual file length.
        actual: u64,
    },
    /// A previous write never finished.
    Interrupted,
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FormatError::NotSpikke => write!(f, "not a spikke graph file"),
            FormatError::UnknownVersion(version) => {
                write!(f, "unsupported graph file version {version}")
            }
            FormatError::UnknownStatus(status) => {
                write!(f, "file is truncated or damaged: unknown status {status}")
            }
            FormatError::BadRecordSizes { node, edge } => write!(
                f,
                "unexpected record sizes {node}/{edge} bytes (expected {NODE_BYTES}/{EDGE_BYTES})"
            ),
            FormatError::ZeroCount => {
                write!(f, "node count and edges per node must be at least 1")
            }
            FormatError::BadShard { index, count } => write!(
                f,
                "file is truncated or damaged: it says it is shard {index} of {count}"
            ),
            FormatError::BadDimensions { nodes } => write!(
                f,
                "file is truncated or damaged: its dimensions don't make a space of {nodes} nodes"
            ),
            FormatError::LengthMismatch { expected, actual } => write!(
                f,
                "file is truncated or damaged: {actual} bytes, expected {expected}"
            ),
            FormatError::Interrupted => write!(
                f,
                "an earlier run was interrupted while writing this file; its contents are \
                 corrupted"
            ),
        }
    }
}

impl Error for FormatError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 7 × 11 × 13 space: 1001 nodes.
    fn space() -> Dimensions {
        Dimensions::try_new(&[7, 11, 13]).expect("valid dimensions")
    }

    fn valid_bytes() -> ([u8; HEADER_LEN], u64) {
        let shape = Shape::try_new(space(), 3).expect("valid shape");
        let header = Header {
            shape,
            status: Status::Complete,
        };
        (header.encode(), shape.file_len())
    }

    #[test]
    fn record_sizes_follow_the_layout() {
        assert_eq!(NODE_BYTES, 17);
        assert_eq!(EDGE_BYTES, 16);
    }

    #[test]
    fn encode_lays_out_fields_little_endian() {
        let header = Header {
            shape: Shape::try_new(space(), 3).unwrap(),
            status: Status::Complete,
        };
        let bytes = header.encode();
        assert_eq!(&bytes[0..8], b"SPIKKEGR");
        assert_eq!(&bytes[8..12], &3u32.to_le_bytes());
        assert_eq!(&bytes[12..16], &0u32.to_le_bytes());
        assert_eq!(&bytes[16..24], &1001u64.to_le_bytes());
        assert_eq!(&bytes[24..32], &3u64.to_le_bytes());
        assert_eq!(&bytes[32..36], &17u32.to_le_bytes());
        assert_eq!(&bytes[36..40], &16u32.to_le_bytes());
        for (k, size) in [7u32, 11, 13, 1, 1].iter().enumerate() {
            assert_eq!(
                &bytes[40 + 4 * k..44 + 4 * k],
                &size.to_le_bytes(),
                "dimension {k}"
            );
        }
        assert_eq!(&bytes[60..64], &0u32.to_le_bytes(), "shard index");
        assert_eq!(&bytes[64..68], &1u32.to_le_bytes(), "shard count");
        assert!(bytes[68..].iter().all(|&b| b == 0));
    }

    #[test]
    fn shape_sizes() {
        let shape = Shape::try_new(space(), 3).unwrap();
        assert_eq!(shape.nodes, 1001);
        assert_eq!(shape.node_section_bytes(), 17_017);
        assert_eq!(shape.edge_section_bytes(), 48_048);
        assert_eq!(shape.edge_section_offset(), 80 + 17_017);
        assert_eq!(shape.file_len(), 80 + 17_017 + 48_048);
    }

    #[test]
    fn decode_round_trips() {
        let shape = Shape::try_new(space(), 3).unwrap();
        let header = Header {
            shape,
            status: Status::Complete,
        };
        let decoded = Header::decode(&header.encode(), shape.file_len()).unwrap();
        assert_eq!(decoded, header);
    }

    #[test]
    fn decode_rejections() {
        let (valid, len) = valid_bytes();

        let mut bytes = valid;
        bytes[0..8].copy_from_slice(b"NOTSPIKE");
        let err = Header::decode(&bytes, len).unwrap_err();
        assert_eq!(err, FormatError::NotSpikke);
        assert!(err.to_string().contains("not a spikke graph file"));

        let mut bytes = valid;
        bytes[8..12].copy_from_slice(&1u32.to_le_bytes());
        assert_eq!(
            Header::decode(&bytes, len).unwrap_err(),
            FormatError::UnknownVersion(1)
        );

        let mut bytes = valid;
        bytes[12..16].copy_from_slice(&1u32.to_le_bytes());
        let err = Header::decode(&bytes, len).unwrap_err();
        assert_eq!(err, FormatError::Interrupted);
        assert!(
            err.to_string()
                .contains("interrupted while writing this file")
        );

        let mut bytes = valid;
        bytes[12..16].copy_from_slice(&7u32.to_le_bytes());
        assert_eq!(
            Header::decode(&bytes, len).unwrap_err(),
            FormatError::UnknownStatus(7)
        );

        let mut bytes = valid;
        bytes[32..36].copy_from_slice(&12u32.to_le_bytes());
        assert_eq!(
            Header::decode(&bytes, len).unwrap_err(),
            FormatError::BadRecordSizes { node: 12, edge: 16 }
        );

        let mut bytes = valid;
        bytes[16..24].copy_from_slice(&0u64.to_le_bytes());
        assert_eq!(
            Header::decode(&bytes, len).unwrap_err(),
            FormatError::ZeroCount
        );

        // 7 × 11 × 14 = 1078 nodes, not 1001.
        let mut bytes = valid;
        bytes[48..52].copy_from_slice(&14u32.to_le_bytes());
        let err = Header::decode(&bytes, len).unwrap_err();
        assert_eq!(err, FormatError::BadDimensions { nodes: 1001 });
        assert!(err.to_string().contains("truncated or damaged"), "{err}");

        // A size of 0 is out of range even when nothing else is wrong.
        let mut bytes = valid;
        bytes[52..56].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(
            Header::decode(&bytes, len).unwrap_err(),
            FormatError::BadDimensions { nodes: 1001 }
        );

        let err = Header::decode(&valid, len - 1).unwrap_err();
        assert_eq!(
            err,
            FormatError::LengthMismatch {
                expected: len,
                actual: len - 1
            }
        );
        assert!(err.to_string().contains("truncated or damaged"));
    }

    #[test]
    fn shards_cover_the_space_without_gaps() {
        // 1001 nodes in 3 shards: 333, 334 and 334 nodes.
        let ranges: Vec<Range<u64>> = (0..3)
            .map(|k| Shard::try_new(k, 3).unwrap().nodes(1001))
            .collect();
        assert_eq!(ranges, [0..333, 333..667, 667..1001]);
        assert_eq!(Shard::WHOLE.nodes(1001), 0..1001);
        // No overflow at the largest space.
        let last = Shard::try_new(u32::MAX - 1, u32::MAX).unwrap();
        assert_eq!(last.nodes(u64::MAX).end, u64::MAX);
    }

    #[test]
    fn shards_parse_and_display() {
        let shard: Shard = "1/3".parse().unwrap();
        assert_eq!((shard.index(), shard.count()), (1, 3));
        assert_eq!(shard.to_string(), "1/3");
        for bad in ["", "1", "3/3", "0/0", "-1/2", "a/b", "1/2/3"] {
            assert!(bad.parse::<Shard>().is_err(), "{bad:?} should fail");
        }
    }

    #[test]
    fn a_shard_header_round_trips_and_is_checked() {
        let shard = Shard::try_new(1, 3).unwrap();
        let shape = Shape::try_new_shard(space(), 3, shard, 0xfeed_beef).unwrap();
        assert_eq!((shape.first_node, shape.nodes), (333, 334));
        assert_eq!(shape.file_len(), 80 + 334 * 17 + 334 * 3 * 16);
        let header = Header {
            shape,
            status: Status::Complete,
        };
        let bytes = header.encode();
        assert_eq!(&bytes[16..24], &334u64.to_le_bytes());
        assert_eq!(&bytes[72..80], &0xfeed_beefu64.to_le_bytes());
        assert_eq!(Header::decode(&bytes, shape.file_len()).unwrap(), header);

        let mut bad = bytes;
        bad[60..64].copy_from_slice(&3u32.to_le_bytes());
        let err = Header::decode(&bad, shape.file_len()).unwrap_err();
        assert_eq!(err, FormatError::BadShard { index: 3, count: 3 });
        assert!(err.to_string().contains("shard 3 of 3"), "{err}");

        // Shard 0 of 3 holds 333 nodes, not the 334 the header says.
        let mut bad = bytes;
        bad[60..64].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(
            Header::decode(&bad, shape.file_len()).unwrap_err(),
            FormatError::BadDimensions { nodes: 334 }
        );

        // More shards than nodes would leave some empty.
        let tiny = Dimensions::try_new(&[2]).unwrap();
        let err = Shape::try_new_shard(tiny, 1, Shard::try_new(0, 3).unwrap(), 0).unwrap_err();
        assert!(err.to_string().contains("would be empty"), "{err}");
    }

    #[test]
    fn writing_status_encodes_as_one() {
        let header = Header {
            shape: Shape::try_new(Dimensions::try_new(&[2]).unwrap(), 2).unwrap(),
            status: Status::Writing,
        };
        assert_eq!(&header.encode()[12..16], &1u32.to_le_bytes());
    }

    #[test]
    fn shape_rejects_zero_edges_and_overflow() {
        assert!(Shape::try_new(space(), 0).is_err());
        let huge = Dimensions::try_new(&[65_536, 65_536, 65_536, 65_535]).unwrap();
        let err = Shape::try_new(huge, 2).unwrap_err().to_string();
        assert!(err.contains("graph too large"), "{err}");
    }

    #[test]
    fn dimensions_pad_with_ones_and_validate() {
        let dimensions = space();
        assert_eq!(dimensions.sizes(), [7, 11, 13, 1, 1]);
        assert_eq!(dimensions.node_count(), 1001);
        assert_eq!(
            Dimensions::try_new(&[65_536; 5]).unwrap_err().to_string(),
            "graph too large: a [65536, 65536, 65536, 65536, 65536] space has over 2^64 nodes"
        );
        for bad in [&[][..], &[0], &[65_537], &[1, 2, 3, 4, 5, 6]] {
            assert!(Dimensions::try_new(bad).is_err(), "{bad:?} should fail");
        }
    }

    #[test]
    fn dimensions_parse_and_display() {
        let parsed: Dimensions = "7x11x13".parse().unwrap();
        assert_eq!(parsed, space());
        assert_eq!(parsed.to_string(), "7x11x13");
        let parsed: Dimensions = "1001".parse().unwrap();
        assert_eq!(parsed.sizes(), [1001, 1, 1, 1, 1]);
        assert_eq!(parsed.to_string(), "1001");
        let parsed: Dimensions = "1x1x1x1x1".parse().unwrap();
        assert_eq!(parsed.to_string(), "1");
        // Inner dimensions of size 1 are kept.
        let parsed: Dimensions = "2x1x3".parse().unwrap();
        assert_eq!(parsed.to_string(), "2x1x3");
        for bad in ["", "x", "4x", "4xx4", "4*4", "-1", "1.5", "0x4", "70000"] {
            assert!(bad.parse::<Dimensions>().is_err(), "{bad:?} should fail");
        }
    }

    #[test]
    fn position_is_mixed_radix_with_dimension_0_first() {
        let dimensions = space();
        assert_eq!(dimensions.position(0), [0, 0, 0, 0, 0]);
        assert_eq!(dimensions.position(1), [1, 0, 0, 0, 0]);
        assert_eq!(dimensions.position(7), [0, 1, 0, 0, 0]);
        assert_eq!(dimensions.position(77), [0, 0, 1, 0, 0]);
        // 1000 = 6 + 7 * (10 + 11 * 12)
        assert_eq!(dimensions.position(1000), [6, 10, 12, 0, 0]);
    }

    #[test]
    fn positions_round_trip_through_bytes() {
        let position = [0, 1, 255, 256, 65_535];
        let mut bytes = [0u8; 10];
        encode_position(&position, &mut bytes);
        assert_eq!(bytes, [0, 0, 1, 0, 255, 0, 0, 1, 255, 255]);
        assert_eq!(decode_position(&bytes), position);
    }
}
