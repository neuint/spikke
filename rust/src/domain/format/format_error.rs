//! Why a header is refused.

use std::error::Error;
use std::fmt;

use crate::domain::format::layout::{MAX_CHANNELS, NODE_BYTES};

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
        /// Edge record size its dimensions need.
        expected_edge: u32,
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
    /// The dimension sizes are out of range, or their space doesn't hold the node count of a
    /// whole network.
    BadDimensions {
        /// Node count found in the file.
        nodes: u64,
    },
    /// The file's shard can't hold the run of nodes the header names: it passes the end of the
    /// space, leaves no node for another shard, or doesn't start or end the space as the first
    /// and the last shard do.
    BadRange {
        /// First node found in the file.
        first: u64,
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
    /// The length of the `synapseTarget` section is below its heads, or isn't the heads and
    /// whole entries.
    BadTargets {
        /// Length found in the header.
        bytes: u64,
    },
    /// The channel count is outside 1..=[`MAX_CHANNELS`].
    BadChannels(u32),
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
            FormatError::BadRecordSizes {
                node,
                edge,
                expected_edge,
            } => write!(
                f,
                "unexpected record sizes {node}/{edge} bytes (expected {NODE_BYTES}/{expected_edge})"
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
            FormatError::BadRange { first, nodes } => write!(
                f,
                "file is truncated or damaged: its shard of the space can't hold the {nodes} \
                 nodes from node {first} that it says it holds"
            ),
            FormatError::LengthMismatch { expected, actual } => write!(
                f,
                "file is truncated or damaged: {actual} bytes, expected {expected}"
            ),
            FormatError::BadTargets { bytes } => write!(
                f,
                "file is truncated or damaged: the synapseTarget section is {bytes} bytes, not \
                 its heads and a whole number of entries"
            ),
            FormatError::BadChannels(channels) => write!(
                f,
                "{channels} channels: a model has 1 to {MAX_CHANNELS} inbox values per node"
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
