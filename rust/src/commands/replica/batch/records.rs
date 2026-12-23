//! The records of a batch and their sizes.

use crate::domain::edge_target::{self, Connect, DestinationChange};
use crate::domain::edit::Edit;
use crate::engine::chunk_processor::Incoming;

/// Bytes of one signal record of a batch: the receiver's index in its file, the channel, the
/// amount.
pub(super) const SIGNAL_RECORD_BYTES: usize = 12;

/// Bytes of one edit record of a batch: the source (the node whose edge it is) as a u64,
/// the edge's index as a u32, the requester as a u64, `k` as a u32, the flags
/// ([`SETS_INFO`], [`SETS_DESTINATION`]), the 5 info bytes and the destination as a u64. What
/// an edit doesn't set is zeros.
pub(super) const EDIT_RECORD_BYTES: usize = 38;

/// Flags of an edit record: it sets the edge's info bytes, where it leads, or both.
pub(super) const SETS_INFO: u8 = 1;

pub(super) const SETS_DESTINATION: u8 = 2;

/// Bytes of one record of a change of destination in a batch (a [`DestinationChange`]): the
/// source (the node whose edge it is) as a u64, the edge's index as a u32, the flags
/// ([`BY_EDIT`]), the requester as a u64 and `k` as a u32 (zeros for an edge's own result), and
/// the destination as a u64; indices in the space.
pub(super) const DESTINATION_RECORD_BYTES: usize = edge_target::DESTINATION_RECORD_BYTES;

/// Flag of a change of destination: an edit made it, not the edge's own result.
pub(super) const BY_EDIT: u8 = 1;

/// Bytes of one record of an edge to add in a batch (a [`Connect`]): the source and the target
/// as u64s, indices in the space.
pub(super) const CONNECT_RECORD_BYTES: usize = 16;

/// A batch with nothing in it: the four counts.
pub const EMPTY_BATCH: [u8; 16] = [0; 16];

/// What a batch holds.
#[derive(Debug, PartialEq, Eq)]
pub struct BatchRecords {
    /// The signals, for the GPU.
    pub signals: Vec<Incoming>,
    /// The edits of the receiving shard's edges, in the order they are applied in.
    pub edits: Vec<Edit>,
    /// Every change of destination the sending shard's tick made, of its own edges (their
    /// own results) and of any (the edits its nodes asked for), in the order they apply in:
    /// every shard's lists follow them.
    pub(super) destinations: Vec<DestinationChange>,
    /// The edges the sending shard's nodes asked to add that lead into the receiving
    /// shard, in the order they are added in.
    pub(super) connects: Vec<Connect>,
}
