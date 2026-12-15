//! The layout of the `synapseTarget` section: the free pointer, a head for each record, and
//! the entries, each the source's position, the synapse's index and the link to the next.

use crate::domain::format::{Dimensions, Position};

/// Byte where the heads start: after the free pointer.
pub const HEADS_START: u64 = 8;

/// Bytes of a link, a head or the free pointer.
pub(super) const LINK_BYTES: u64 = 8;

/// Bytes of an entry's synapse index.
pub(super) const INDEX_BYTES: u64 = 4;

/// The index of a synapse that isn't one of its source's edges: added by `connect`.
pub const NO_INDEX: u32 = u32::MAX;

/// Bytes of one record of a change of destination in a replica's batch (a [`DestinationChange`],
/// or an [`OwnMove`] as one): the source as a u64, the synapse's index as a u32, a flag byte, the
/// requester as a u64 and `k` as a u32 (zeros for a synapse's own result), and the destination as
/// a u64. Here for the plan, which counts the batches a replica keeps.
pub const DESTINATION_RECORD_BYTES: usize = 33;

/// Size of one entry: the source's coordinates, the synapse index and the link.
#[must_use]
pub fn entry_bytes(dimensions: Dimensions) -> u64 {
    dimensions.edge_to_bytes() + INDEX_BYTES + LINK_BYTES
}

/// Size of the free pointer and the heads of `nodes` nodes: where the heap starts.
#[must_use]
pub fn heads_bytes(nodes: u64) -> u64 {
    HEADS_START + LINK_BYTES * nodes
}

/// One entry of a list: a source and which of its edges the synapse is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub source: Position,
    /// Index among the source's edges, or [`NO_INDEX`].
    pub index: u32,
}
