//! On-disk graph file format, version 1.
//!
//! A file is a 64-byte header followed by the node section and the edge section, back to back
//! with no padding. All integers are little-endian.
//!
//! Header layout:
//!
//! | Bytes   | Field                                     |
//! |---------|-------------------------------------------|
//! | 0..8    | magic `SPIKKEGR`                          |
//! | 8..12   | version (`1`)                             |
//! | 12..16  | status (`0` complete, `1` being written)  |
//! | 16..24  | node count                                |
//! | 24..32  | edges per node                            |
//! | 32..36  | node record size (12)                     |
//! | 36..40  | edge record size (14)                     |
//! | 40..64  | zero                                      |

use std::error::Error;
use std::fmt;

use crate::gpu;

/// Size of the file header in bytes.
pub const HEADER_BYTES: u64 = 64;
/// Size of one node record in bytes.
pub const NODE_BYTES: u64 = 12;
/// Size of one edge record in bytes.
pub const EDGE_BYTES: u64 = 14;

const MAGIC: &[u8; 8] = b"SPIKKEGR";
const VERSION: u32 = 1;
const STATUS_COMPLETE: u32 = 0;
const STATUS_WRITING: u32 = 1;

/// Node and edge counts of a graph, and the file layout they imply.
///
/// Construction checks that the whole file length fits in `u64`, so the size methods use plain
/// arithmetic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// Number of nodes.
    pub nodes: u64,
    /// Number of edges per node.
    pub edges_per_node: u64,
}

impl Shape {
    /// Validates the counts: both must be at least 1 and the file length must fit in `u64`.
    pub fn try_new(nodes: u64, edges_per_node: u64) -> gpu::Result<Shape> {
        if nodes == 0 || edges_per_node == 0 {
            return Err(FormatError::ZeroCount.into());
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
            nodes,
            edges_per_node,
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
    /// Graph dimensions.
    pub shape: Shape,
    /// Write status.
    pub status: Status,
}

impl Header {
    /// Serializes the header into its 64-byte on-disk form.
    #[must_use]
    pub fn encode(&self) -> [u8; 64] {
        let status: u32 = match self.status {
            Status::Complete => STATUS_COMPLETE,
            Status::Writing => STATUS_WRITING,
        };
        let mut bytes = [0u8; 64];
        bytes[0..8].copy_from_slice(MAGIC);
        bytes[8..12].copy_from_slice(&VERSION.to_le_bytes());
        bytes[12..16].copy_from_slice(&status.to_le_bytes());
        bytes[16..24].copy_from_slice(&self.shape.nodes.to_le_bytes());
        bytes[24..32].copy_from_slice(&self.shape.edges_per_node.to_le_bytes());
        bytes[32..36].copy_from_slice(&(NODE_BYTES as u32).to_le_bytes());
        bytes[36..40].copy_from_slice(&(EDGE_BYTES as u32).to_le_bytes());
        bytes
    }

    /// Parses and validates a header read from a file of `file_len` bytes.
    ///
    /// Checks, in order: magic, version, status value, record sizes, counts, file length. A header
    /// with status `Writing` is reported as [`FormatError::Interrupted`], so a successfully
    /// decoded header is always [`Status::Complete`].
    pub fn decode(bytes: &[u8; 64], file_len: u64) -> Result<Header, FormatError> {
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
        // Counts whose file length overflows `u64` can never match a real file, so they are
        // reported as a length mismatch against the largest representable length.
        let Ok(shape) = Shape::try_new(nodes, edges_per_node) else {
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

fn read_u32(bytes: &[u8; 64], offset: usize) -> u32 {
    let field: [u8; 4] = bytes[offset..offset + 4]
        .try_into()
        .expect("slice is exactly 4 bytes");
    u32::from_le_bytes(field)
}

fn read_u64(bytes: &[u8; 64], offset: usize) -> u64 {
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

    fn valid_bytes() -> ([u8; 64], u64) {
        let shape = Shape::try_new(1001, 3).expect("valid shape");
        let header = Header {
            shape,
            status: Status::Complete,
        };
        (header.encode(), shape.file_len())
    }

    #[test]
    fn encode_lays_out_fields_little_endian() {
        let header = Header {
            shape: Shape::try_new(1001, 3).unwrap(),
            status: Status::Complete,
        };
        let bytes = header.encode();
        assert_eq!(&bytes[0..8], b"SPIKKEGR");
        assert_eq!(&bytes[8..12], &1u32.to_le_bytes());
        assert_eq!(&bytes[12..16], &0u32.to_le_bytes());
        assert_eq!(&bytes[16..24], &1001u64.to_le_bytes());
        assert_eq!(&bytes[24..32], &3u64.to_le_bytes());
        assert_eq!(&bytes[32..36], &12u32.to_le_bytes());
        assert_eq!(&bytes[36..40], &14u32.to_le_bytes());
        assert!(bytes[40..].iter().all(|&b| b == 0));
    }

    #[test]
    fn shape_sizes() {
        let shape = Shape::try_new(1001, 3).unwrap();
        assert_eq!(shape.node_section_bytes(), 12_012);
        assert_eq!(shape.edge_section_bytes(), 42_042);
        assert_eq!(shape.edge_section_offset(), 64 + 12_012);
        assert_eq!(shape.file_len(), 64 + 12_012 + 42_042);
    }

    #[test]
    fn decode_round_trips() {
        let shape = Shape::try_new(1001, 3).unwrap();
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
        bytes[8..12].copy_from_slice(&2u32.to_le_bytes());
        assert_eq!(
            Header::decode(&bytes, len).unwrap_err(),
            FormatError::UnknownVersion(2)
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
        bytes[32..36].copy_from_slice(&16u32.to_le_bytes());
        assert_eq!(
            Header::decode(&bytes, len).unwrap_err(),
            FormatError::BadRecordSizes { node: 16, edge: 14 }
        );

        let mut bytes = valid;
        bytes[16..24].copy_from_slice(&0u64.to_le_bytes());
        assert_eq!(
            Header::decode(&bytes, len).unwrap_err(),
            FormatError::ZeroCount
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
    fn writing_status_encodes_as_one() {
        let header = Header {
            shape: Shape::try_new(2, 2).unwrap(),
            status: Status::Writing,
        };
        assert_eq!(&header.encode()[12..16], &1u32.to_le_bytes());
    }

    #[test]
    fn shape_rejects_zero_and_overflow() {
        assert!(Shape::try_new(0, 3).is_err());
        assert!(Shape::try_new(3, 0).is_err());
        let err = Shape::try_new(u64::MAX, 2).unwrap_err().to_string();
        assert!(err.contains("graph too large"), "{err}");
    }
}
