//! What one node of a chunk costs: on the GPU (its records, outboxes and staging) and on the
//! host.

use crate::domain::edit::{self, Edit};
use crate::domain::format::{NODE_BYTES, Shape, Shard};
use crate::domain::plan::asks::Asks;
use crate::domain::plan::tier::Tier;
use crate::domain::synapse_target::{self, Connect};
use crate::platform::gpu::GpuLimits;

/// GPU bytes of the outbox for one edge: a signal to another shard is 5 words (see
/// `OUTBOX_RECORD_SIZE` in `shaders/core/constants.wesl`). A whole network has no outbox.
const OUTBOX_BYTES_PER_EDGE: u64 = 20;

/// Bytes of the outbox per node of a chunk: room for a signal from every edge, if the file is
/// one shard of several.
pub(super) fn outbox_bytes_per_node(shape: Shape) -> u64 {
    if shape.shard == Shard::WHOLE {
        0
    } else {
        OUTBOX_BYTES_PER_EDGE.saturating_mul(shape.edges_per_node)
    }
}

/// GPU bytes of the connect outbox per node of a chunk: room for the synapse each node may ask to
/// add in a tick, when the model declares `connect` (see `connects` in `shaders/core/bindings.wesl`).
pub(super) fn connect_bytes_per_node(shape: Shape, connects: bool) -> u64 {
    u64::from(connects) * synapse_target::connect_record_words(shape.dimensions.count()) * 4
}

/// GPU bytes of the edit outbox per node of a chunk: room for the `changes` edits of synapses
/// (the model's `CHANGES`) each node may ask for in a tick (see `edits` in
/// `shaders/core/bindings.wesl`).
pub(super) fn edit_bytes_per_node(shape: Shape, changes: u32) -> u64 {
    u64::from(changes).saturating_mul(edit::record_words(shape.dimensions.count()) * 4)
}

/// Host bytes of one edit of a synapse: a tick's edits are held as [`Edit`]s, those of every
/// chunk, until the barrier sorts and applies them (`ChunkProcessor::take_edits`,
/// `edit::route_edits`, sorted in place). 48 bytes, not the GPU's record of
/// `edit::record_words`.
const EDIT_HOST_BYTES: u64 = size_of::<Edit>() as u64;

/// Host bytes of a tick's edits of synapses in a file of `shape`, run by a model whose neurons
/// ask for `changes` edits each: held whole, in every tier.
pub(super) fn edit_host_bytes(shape: Shape, changes: u32) -> u64 {
    u64::from(changes)
        .saturating_mul(shape.nodes)
        .saturating_mul(EDIT_HOST_BYTES)
}

/// Host bytes of one synapse a node asks to add, at the barrier, where it is held three times:
/// as the [`Connect`] the processor collected from every chunk (`ChunkProcessor::take_connects`),
/// in the copy `synapse_target::route_connects` makes for the part it leads into, and as the
/// `(source, index, record)` that `SynapseTargets::apply_barrier` sorts with the moves. 56 bytes,
/// not the GPU's record of `synapse_target::connect_record_words`. What it adds to the section is
/// in the room the run reserves for it.
const CONNECT_HOST_BYTES: u64 = (2 * size_of::<Connect>() + size_of::<(u64, u32, u64)>()) as u64;

/// Host bytes of a tick's synapses to add in a file of `shape`, run by a model whose neurons each
/// ask for one when `connects`: held whole, in every tier.
pub(super) fn connect_host_bytes(shape: Shape, connects: bool) -> u64 {
    u64::from(connects)
        .saturating_mul(shape.nodes)
        .saturating_mul(CONNECT_HOST_BYTES)
}

/// GPU bytes per edge of the list of the edges a tick changed: an index of 4 bytes (see
/// `changed` in `shaders/core/bindings.wesl`).
const CHANGED_BYTES_PER_EDGE: u64 = 4;

/// Largest staging buffer the records of the edges a tick changed are gathered into, in
/// batches (`packed` in `shaders/core/bindings.wesl`): 16 MiB.
const STAGING_BYTES: u64 = 16 << 20;

/// Words of one edge record in the staging buffer: the record, padded to whole words.
#[must_use]
pub fn staging_record_words(shape: Shape) -> u64 {
    shape.edge_bytes().div_ceil(4)
}

/// Records the staging buffer of a chunk of `chunk_nodes` nodes holds: as many whole records as
/// fit in the smaller of the chunk's edge bytes and [`STAGING_BYTES`], and at least one. A tick
/// that changes more is gathered in several batches.
#[must_use]
pub fn staging_records(shape: Shape, chunk_nodes: u64) -> u64 {
    let edge_bytes = chunk_nodes
        .saturating_mul(shape.edges_per_node)
        .saturating_mul(shape.edge_bytes());
    let record = staging_record_words(shape).saturating_mul(4);
    (edge_bytes.min(STAGING_BYTES) / record).max(1)
}

/// GPU bytes of the staging buffer of a chunk of `chunk_nodes` nodes.
fn staging_bytes(shape: Shape, chunk_nodes: u64) -> u64 {
    staging_records(shape, chunk_nodes).saturating_mul(staging_record_words(shape) * 4)
}

/// GPU bytes of one node of a chunk, besides the staging buffer: its record, its edges, and
/// room for each edge in the outbox (of a shard) and in the list of the edges a tick changed,
/// for its edits in the edit outbox and for its synapse to add in the connect outbox.
pub(super) fn gpu_bytes_per_node(shape: Shape, asks: Asks) -> u64 {
    let edge_bytes = shape.edge_bytes().saturating_mul(shape.edges_per_node);
    NODE_BYTES
        .saturating_add(edge_bytes)
        .saturating_add(outbox_bytes_per_node(shape))
        .saturating_add(CHANGED_BYTES_PER_EDGE.saturating_mul(shape.edges_per_node))
        .saturating_add(edit_bytes_per_node(shape, asks.changes))
        .saturating_add(connect_bytes_per_node(shape, asks.connects))
}

/// GPU bytes of a chunk of `chunk_nodes` nodes: theirs, and the staging buffer.
pub(super) fn gpu_bytes_of_chunk(shape: Shape, asks: Asks, chunk_nodes: u64) -> u64 {
    chunk_nodes
        .saturating_mul(gpu_bytes_per_node(shape, asks))
        .saturating_add(staging_bytes(shape, chunk_nodes))
}

/// Host bytes of one node of a chunk in `tier`: two copies of its records, or three in the `file`
/// tier, and on memory the GPU shares with the host its GPU buffers too.
pub(super) fn host_bytes_per_node(shape: Shape, asks: Asks, limits: &GpuLimits, tier: Tier) -> u64 {
    let per_node =
        NODE_BYTES.saturating_add(shape.edge_bytes().saturating_mul(shape.edges_per_node));
    let copies = 2 + u64::from(tier == Tier::File);
    let gpu = if limits.shared_memory {
        gpu_bytes_per_node(shape, asks)
    } else {
        0
    };
    copies.saturating_mul(per_node).saturating_add(gpu)
}

#[cfg(test)]
mod tests;
