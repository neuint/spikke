//! `ChunkProcessor`: the pipelines and buffers of one run, sized for its largest chunk, and
//! the two inbox buffers of the whole file.

use std::time::Duration;

use wgpu::{Buffer, ComputePipeline};

use crate::domain::edit::Edit;
use crate::domain::format::{NODE_BYTES, Shape};
use crate::domain::synapse_target::{Connect, OwnMove};
use crate::engine::chunk_processor::params::{NODES_PER_INVOCATION, Params, Sent, WORKGROUP_SIZE};
use crate::platform::error::Result;
use crate::platform::gpu::{self, Gpu};

/// The chunk whose records are in the GPU buffers.
#[derive(Clone, Copy, Debug)]
pub(super) struct Loaded {
    pub(super) first_node: u64,
    pub(super) count: u64,
}

/// Runs the shader over chunks of up to `chunk_nodes` nodes, reusing the pipelines and one set
/// of device buffers.
pub struct ChunkProcessor<'gpu> {
    pub(super) gpu: &'gpu Gpu,
    pub(super) shape: Shape,
    pub(super) chunk_nodes: u64,
    pub(super) create: ComputePipeline,
    pub(super) tick: ComputePipeline,
    pub(super) deliver: ComputePipeline,
    pub(super) seal: ComputePipeline,
    pub(super) gather: ComputePipeline,
    pub(super) destinations: ComputePipeline,
    pub(super) nodes: Buffer,
    pub(super) edges: Buffer,
    pub(super) params: Buffer,
    /// Size of each dimension, uploaded once.
    pub(super) dimensions: Buffer,
    /// Position of the current chunk's first node.
    pub(super) first_position: Buffer,
    /// Positions of the file's first and last node, uploaded once.
    pub(super) shard_bounds: Buffer,
    /// What every node of the file was sent in the last tick.
    pub(super) inbox: Buffer,
    /// What they are being sent in the tick that is running.
    pub(super) next_inbox: Buffer,
    /// Signals to nodes of other shards, as the shader leaves them: a count, then records.
    pub(super) outbox: Buffer,
    /// Signals the outbox has room for: every edge of a chunk, or none for a whole network.
    pub(super) outbox_capacity: u32,
    /// Signals from other shards, on their way into `next_inbox`.
    pub(super) incoming: Buffer,
    /// Edits of synapses the neurons asked for, as the shader leaves them: a count, then records.
    pub(super) edit_outbox: Buffer,
    /// Edits the edit outbox has room for: the model's `CHANGES` for every node of a chunk.
    pub(super) edit_capacity: u32,
    /// Synapses the nodes asked to add, as the shader leaves them: a count, then records.
    pub(super) connect_outbox: Buffer,
    /// Synapses the connect outbox has room for: one for every node of a chunk, or none for a
    /// model without `connect`.
    pub(super) connect_capacity: u32,
    /// The view of the lists of the chunk being run (`SynapseTargets::view`), which `tick` reads
    /// (see [`ChunkProcessor::set_view`]).
    pub(super) view: Buffer,
    /// The most bytes a view may take: the buffer the plan made room for (`plan::view_capacity`).
    pub(super) view_capacity: u64,
    /// Sums over what the running tick made of the file (see `domain/digest.rs`).
    pub(super) digest: Buffer,
    /// The output of each node of the chunk in the tick it last ran, a word each.
    pub(super) outputs: Buffer,
    /// One word: the nodes the last `tick` dispatch ran, counted by the shader.
    pub(super) ran: Buffer,
    /// The edges the last `tick` dispatch wrote: a count, then their indices in the chunk.
    pub(super) changed: Buffer,
    /// A staging buffer for the records of the edges in `changed`, a batch at a time, as
    /// `gather` copies them.
    pub(super) packed: Buffer,
    /// The records `packed` holds (see [`plan::staging_records`]).
    pub(super) packed_records: u64,
    /// Where the synapses of a `destinations` dispatch lead, made on the first one: only
    /// `create` asks.
    pub(super) destination_words: Option<Buffer>,
    /// What the current tick sent to other shards so far.
    pub(super) sent: Vec<Sent>,
    /// The edits of synapses the current tick asked for so far.
    pub(super) edits: Vec<Edit>,
    /// The synapses the current tick asked to add so far.
    pub(super) connects: Vec<Connect>,
    /// The synapses of the file whose own results so far in the current tick lead elsewhere.
    pub(super) moved: Vec<OwnMove>,
    pub(super) loaded: Option<Loaded>,
    /// The tick the next dispatch runs.
    pub(super) tick_number: u64,
    pub(super) gpu_time: Duration,
}

impl<'gpu> ChunkProcessor<'gpu> {
    /// Whether a view of `view_bytes` bytes is within the room the plan made for a chunk's view:
    /// what [`ChunkProcessor::set_view`] takes.
    #[must_use]
    pub fn has_room_for(&self, view_bytes: u64) -> bool {
        view_bytes <= self.view_capacity
    }

    /// The most bytes a chunk's view may take (`plan::view_capacity`).
    #[must_use]
    pub fn view_capacity(&self) -> u64 {
        self.view_capacity
    }

    /// The nodes of a chunk: each chunk but the last of the file has that many.
    #[must_use]
    pub fn chunk_nodes(&self) -> u64 {
        self.chunk_nodes
    }

    /// Checks that `node_bytes` and `edge_bytes` are the sizes of the records of a chunk that
    /// starts at `first_node`, and returns its node count.
    pub(super) fn check(
        &self,
        first_node: u64,
        node_bytes: usize,
        edge_bytes: usize,
    ) -> Result<u64> {
        let count = node_bytes as u64 / NODE_BYTES;
        if !(node_bytes as u64).is_multiple_of(NODE_BYTES)
            || count == 0
            || count > self.chunk_nodes
            || first_node
                .checked_add(count)
                .is_none_or(|end| end > self.shape.nodes)
            || edge_bytes as u64 != count * self.shape.edges_per_node * self.shape.edge_bytes()
        {
            return Err(format!(
                "chunk at node {first_node} has {node_bytes} node bytes and {edge_bytes} edge \
                 bytes, which don't fit {} nodes of at most {} per chunk",
                self.shape.nodes, self.chunk_nodes
            )
            .into());
        }
        Ok(count)
    }

    /// Tells the shader which chunk the buffers hold and which tick runs.
    pub(super) fn write_params(&self, chunk: Loaded) -> Result<()> {
        // `first_node` counts within the file; a shard's file starts further into the space.
        let first_position = self
            .shape
            .dimensions
            .position(self.shape.first_node + chunk.first_node);
        let used = self.shape.dimensions.count() as usize;
        self.gpu.upload(
            &self.first_position,
            bytemuck::cast_slice(&first_position[..used]),
        )?;
        let params = Params {
            node_count: chunk.count as u32,
            edges_per_node: self.shape.edges_per_node as u32,
            dimension_count: self.shape.dimensions.count() as u32,
            first_node: chunk.first_node as u32,
            shard_nodes: self.shape.nodes as u32,
            tick: self.tick_number as u32,
            network_low: self.shape.network as u32,
            network_high: (self.shape.network >> 32) as u32,
            outbox_capacity: self.outbox_capacity,
            incoming_count: 0,
            changed_first: 0,
            changed_count: 0,
            edit_capacity: self.edit_capacity,
            connect_capacity: self.connect_capacity,
        };
        self.gpu
            .queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        Ok(())
    }

    pub(super) fn group_count(chunk: Loaded) -> u32 {
        let invocations = (chunk.count as u32).div_ceil(NODES_PER_INVOCATION);
        gpu::group_count(invocations, WORKGROUP_SIZE)
    }

    /// The file whose chunks this runs.
    #[must_use]
    pub fn shape(&self) -> Shape {
        self.shape
    }

    /// The tick the next dispatch runs: the number of ticks the network has been through.
    #[must_use]
    pub fn tick(&self) -> u64 {
        self.tick_number
    }

    /// Makes `tick` the tick that is running: a replica that took the result of a later tick
    /// from another one goes on from there.
    pub fn set_tick(&mut self, tick: u64) {
        self.tick_number = tick;
    }

    /// Total GPU time of every dispatch so far (wall-clock time of each dispatch if the device
    /// has no timestamp queries).
    #[must_use]
    pub fn gpu_time(&self) -> Duration {
        self.gpu_time
    }
}
