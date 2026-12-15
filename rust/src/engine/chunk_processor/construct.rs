//! Building a processor: every size checked against the GPU's limits before a buffer is made.

use std::time::Duration;

use wgpu::{BufferDescriptor, BufferUsages, ComputePipeline};

use crate::domain::digest;
use crate::domain::edit;
use crate::domain::format::{NODE_BYTES, Shape, Shard};
use crate::domain::model::Model;
use crate::domain::plan;
use crate::domain::synapse_target;
use crate::engine::chunk_processor::outboxes;
use crate::engine::chunk_processor::params::{
    INCOMING_CAPACITY, Incoming, OUTPUT_BYTES, Params, TICK_STORAGE_BUFFERS, WORKGROUP_SIZE,
};
use crate::engine::chunk_processor::processor::ChunkProcessor;
use crate::platform::error::Result;
use crate::platform::gpu::Gpu;

/// The largest storage buffer one binding of the GPU holds.
pub(super) fn binding_cap(gpu: &Gpu) -> u64 {
    let limits = gpu.device.limits();
    limits
        .max_storage_buffer_binding_size
        .min(limits.max_buffer_size)
}

/// Bytes of the view buffer when the run holds no views (`create`): the length word of an empty
/// view of no node. No dispatch of `create` reads it.
const NO_VIEW_BYTES: u64 = synapse_target::HEADS_START;

impl<'gpu> ChunkProcessor<'gpu> {
    /// Builds the pipelines of `model` and the buffers for chunks of `chunk_nodes` nodes of
    /// `shape`, with empty inboxes and a buffer of `view_capacity` bytes for the view of a
    /// chunk's lists (`plan::view_capacity`, 0 for `create`); the next tick is number `tick`.
    /// Fails if the buffers exceed the device's limits.
    pub fn try_new(
        gpu: &'gpu Gpu,
        shape: Shape,
        chunk_nodes: u64,
        view_capacity: u64,
        model: &Model,
        tick: u64,
    ) -> Result<Self> {
        let chunk_edges = check_chunk(gpu, shape, chunk_nodes, model)?;
        let edge_bytes = chunk_edges * shape.edge_bytes();
        let pipelines = Pipelines::build(gpu, shape, model)?;
        let used = shape.dimensions.count() as usize;
        let rooms = OutboxRooms::of(shape, chunk_nodes, model)?;
        let packed_records = plan::staging_records(shape, chunk_nodes);
        let params = gpu.buffer(&BufferDescriptor {
            label: Some("params"),
            size: size_of::<Params>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })?;
        let position_bytes = (used * size_of::<u32>()) as u64;
        let dimensions = gpu.storage(position_bytes)?;
        gpu.upload(
            &dimensions,
            bytemuck::cast_slice(&shape.dimensions.sizes()[..used]),
        )?;
        let shard_bounds = gpu.storage(2 * position_bytes)?;
        let first = shape.dimensions.position(shape.first_node);
        let last = shape
            .dimensions
            .position(shape.first_node + shape.nodes - 1);
        let bounds = [&first[..used], &last[..used]].concat();
        gpu.upload(&shard_bounds, bytemuck::cast_slice(&bounds))?;
        let inbox_bytes = shape.inbox_section_bytes();
        let inboxes = |what: &str| {
            gpu.storage(inbox_bytes).map_err(|err| {
                format!(
                    "the {what} inboxes of {} nodes × {} channels don't fit the GPU: {err}",
                    shape.nodes, shape.channels
                )
            })
        };
        // Before the lists: a file too large for both is told about its inboxes.
        let (inbox, next_inbox) = (inboxes("current")?, inboxes("next")?);
        synapse_target::check_fits(view_capacity, binding_cap(gpu))?;
        // Empty until the run gives a chunk's (`set_view`).
        let view = gpu.storage(view_capacity.max(NO_VIEW_BYTES))?;
        Ok(Self {
            gpu,
            shape,
            chunk_nodes,
            create: pipelines.create,
            tick: pipelines.tick,
            deliver: pipelines.deliver,
            seal: pipelines.seal,
            gather: pipelines.gather,
            destinations: pipelines.destinations,
            nodes: gpu.storage(chunk_nodes * NODE_BYTES)?,
            edges: gpu.storage(edge_bytes)?,
            params,
            dimensions,
            first_position: gpu.storage(position_bytes)?,
            shard_bounds,
            inbox,
            next_inbox,
            outbox: gpu.storage(rooms.outbox_bytes)?,
            outbox_capacity: rooms.outbox_capacity,
            incoming: gpu.storage((INCOMING_CAPACITY * size_of::<Incoming>()) as u64)?,
            edit_outbox: gpu.storage(rooms.edit_bytes)?,
            edit_capacity: rooms.edit_capacity,
            connect_outbox: gpu.storage(rooms.connect_bytes)?,
            connect_capacity: rooms.connect_capacity,
            view,
            view_capacity,
            digest: gpu.storage(digest::buffer_bytes(shape.nodes))?,
            outputs: gpu.storage(chunk_nodes * OUTPUT_BYTES)?,
            ran: gpu.storage(size_of::<u32>() as u64)?,
            changed: gpu.storage((1 + chunk_edges) * size_of::<u32>() as u64)?,
            packed: gpu.storage(packed_records * plan::staging_record_words(shape) * 4)?,
            packed_records,
            destination_words: None,
            sent: Vec::new(),
            edits: Vec::new(),
            connects: Vec::new(),
            moved: Vec::new(),
            loaded: None,
            tick_number: tick,
            gpu_time: Duration::ZERO,
        })
    }
}

/// Refuses a chunk of `chunk_nodes` nodes of `shape`, run by `model`, that the buffers can't
/// index or the GPU can't bind, before anything is built. Returns the edges of a chunk.
fn check_chunk(gpu: &Gpu, shape: Shape, chunk_nodes: u64, model: &Model) -> Result<u64> {
    if chunk_nodes == 0 {
        return Err("chunk must hold at least one node".into());
    }
    if u32::try_from(shape.edges_per_node).is_err() {
        return Err(format!("{} edges per node exceed u32", shape.edges_per_node).into());
    }
    if model.channels != shape.channels {
        return Err(format!(
            "the model has {} channels, the graph {}",
            model.channels, shape.channels
        )
        .into());
    }
    // The inboxes of the whole file are one buffer, indexed with 32 bits.
    if u32::try_from(shape.nodes).is_err() {
        return Err(format!(
            "{} nodes in one file: their inboxes don't fit one GPU buffer; split the network \
             into shards (--shard)",
            shape.nodes
        )
        .into());
    }
    let chunk_edges = chunk_nodes
        .checked_mul(shape.edges_per_node)
        .ok_or("chunk edge count overflows u64")?;
    chunk_edges
        .checked_mul(shape.edge_bytes())
        .ok_or("chunk edge bytes overflow u64")?;
    // `changed` names the edges of a chunk with 32 bits, after its count.
    if u32::try_from(chunk_edges).is_err() {
        return Err(format!(
            "a chunk of {chunk_edges} edges: their indices don't fit 32 bits; use a smaller \
             --gpu-budget"
        )
        .into());
    }
    let storage_buffers = gpu.device.limits().max_storage_buffers_per_shader_stage;
    if storage_buffers < TICK_STORAGE_BUFFERS {
        return Err(format!(
            "a tick binds {TICK_STORAGE_BUFFERS} storage buffers, and this GPU allows \
             {storage_buffers} per shader stage (max_storage_buffers_per_shader_stage)"
        )
        .into());
    }
    Ok(chunk_edges)
}

/// The pipelines of the shader's entry points.
struct Pipelines {
    create: ComputePipeline,
    tick: ComputePipeline,
    deliver: ComputePipeline,
    seal: ComputePipeline,
    gather: ComputePipeline,
    destinations: ComputePipeline,
}

impl Pipelines {
    /// Compiles the .wesl files with `model` for the number of dimensions the space of `shape`
    /// uses, and builds a pipeline for each entry point. Line numbers in shader diagnostics
    /// refer to the generated WGSL.
    fn build(gpu: &Gpu, shape: Shape, model: &Model) -> Result<Self> {
        let overrides = [("WORKGROUP_SIZE", f64::from(WORKGROUP_SIZE))];
        let wgsl = model.wgsl_for(shape.dimensions.count())?;
        Ok(Self {
            create: gpu.pipeline(&wgsl, "create", &overrides)?,
            tick: gpu.pipeline(&wgsl, "tick", &overrides)?,
            deliver: gpu.pipeline(&wgsl, "deliver", &overrides)?,
            seal: gpu.pipeline(&wgsl, "seal", &overrides)?,
            gather: gpu.pipeline(&wgsl, "gather", &overrides)?,
            destinations: gpu.pipeline(&wgsl, "destinations", &overrides)?,
        })
    }
}

/// The records each outbox of a chunk has room for, and the bytes of its buffer: a count word,
/// then the records (room for one when it holds none: a binding can't be empty).
struct OutboxRooms {
    /// Signals to nodes of other shards.
    outbox_capacity: u32,
    outbox_bytes: u64,
    /// Edits of synapses.
    edit_capacity: u32,
    edit_bytes: u64,
    /// Synapses to add.
    connect_capacity: u32,
    connect_bytes: u64,
}

impl OutboxRooms {
    /// The rooms for a chunk of `chunk_nodes` nodes of `shape`, run by `model`.
    fn of(shape: Shape, chunk_nodes: u64, model: &Model) -> Result<Self> {
        let used = shape.dimensions.count() as usize;
        let count_word = size_of::<u32>() as u64;
        // Every edge of a chunk can lead to another shard; a whole network has no other.
        let outbox_capacity = if shape.shard == Shard::WHOLE {
            0
        } else {
            chunk_nodes
                .checked_mul(shape.edges_per_node)
                .and_then(|edges| u32::try_from(edges).ok())
                .ok_or("a chunk's edges don't fit the outbox: use a smaller --gpu-budget")?
        };
        let edit_capacity = u64::from(model.changes)
            .checked_mul(chunk_nodes)
            .and_then(|edits| u32::try_from(edits).ok())
            .ok_or("a chunk's edits don't fit the edit outbox: use a smaller --gpu-budget")?;
        let edit_bytes =
            count_word + u64::from(edit_capacity.max(1)) * edit::record_words(used as u64) * 4;
        let connect_capacity = if model.connects {
            u32::try_from(chunk_nodes).map_err(|_| {
                "a chunk's synapses to add don't fit the connect outbox: use a smaller --gpu-budget"
            })?
        } else {
            0
        };
        let connect_bytes = count_word
            + u64::from(connect_capacity.max(1))
                * synapse_target::connect_record_words(used as u64)
                * 4;
        let record_bytes = (outboxes::outbox_record_words(used) * size_of::<u32>()) as u64;
        let outbox_bytes = count_word + u64::from(outbox_capacity.max(1)) * record_bytes;
        Ok(Self {
            outbox_capacity,
            outbox_bytes,
            edit_capacity,
            edit_bytes,
            connect_capacity,
            connect_bytes,
        })
    }
}

#[cfg(test)]
mod tests;
