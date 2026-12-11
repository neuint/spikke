//! GPU steps for one chunk of consecutive nodes: `create` fills the chunk's records from the
//! model, `tick` advances its nodes by one tick. The inboxes of every node of the file stay on
//! the GPU for the whole run: what the nodes were sent in the last tick, and what they are being
//! sent in this one.

use std::mem;
use std::time::Duration;

use bytemuck::{Pod, Zeroable};
use wgpu::{Buffer, BufferDescriptor, BufferUsages, ComputePipeline};

use crate::digest;
use crate::format::{NODE_BYTES, Shape, Shard};
use crate::gpu::{self, Gpu, Result};
use crate::model::Model;

const WORKGROUP_SIZE: u32 = 256;

/// Nodes one shader invocation handles; `NEURONS_PER_INVOCATION` in `shaders/constants.wesl`.
pub const NODES_PER_INVOCATION: u32 = 4;

/// Bytes of a node's output in a tick: one little-endian u32.
pub const OUTPUT_BYTES: u64 = 4;

/// Words of one outbox record in a space that uses `dimensions` dimensions: a word per
/// coordinate, the channel and the amount. `OUTBOX_RECORD_SIZE` in `shaders/constants.wesl`.
fn outbox_record_words(dimensions: usize) -> usize {
    dimensions + 2
}

/// Records one `deliver` dispatch takes: 3 MiB of the GPU.
const INCOMING_CAPACITY: usize = 1 << 18;

/// A signal a node of this file sent to a node of another shard in the current tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Sent {
    /// The receiver's index in the whole space.
    pub to: u64,
    /// The inbox value it is added to.
    pub channel: u32,
    /// What is added.
    pub amount: i32,
}

/// A signal from another shard for a node of this file; field for field a record of the
/// shader's `incoming`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
pub struct Incoming {
    /// The receiver's index in this file.
    pub node: u32,
    /// The inbox value it is added to.
    pub channel: u32,
    /// What is added.
    pub amount: i32,
}

/// Shader parameters; field for field the WGSL `Params` struct in `shaders/structs.wesl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Params {
    /// Nodes in the chunk.
    pub node_count: u32,
    /// Edges per node.
    pub edges_per_node: u32,
    /// Dimensions the space uses: an edge stores a coordinate for each.
    pub dimension_count: u32,
    /// Index within the file of the chunk's first node.
    pub first_node: u32,
    /// Nodes in the file.
    pub shard_nodes: u32,
    /// The tick being run (its low 32 bits).
    pub tick: u32,
    /// The network id, low half.
    pub network_low: u32,
    /// The network id, high half.
    pub network_high: u32,
    /// Signals the outbox has room for.
    pub outbox_capacity: u32,
    /// Records of `incoming` to deliver.
    pub incoming_count: u32,
}

/// The chunk whose records are in the GPU buffers.
#[derive(Clone, Copy, Debug)]
struct Loaded {
    first_node: u64,
    count: u64,
}

/// Runs the shader over chunks of up to `chunk_nodes` nodes, reusing the pipelines and one set
/// of device buffers.
pub struct ChunkProcessor<'gpu> {
    gpu: &'gpu Gpu,
    shape: Shape,
    chunk_nodes: u64,
    create: ComputePipeline,
    tick: ComputePipeline,
    deliver: ComputePipeline,
    seal: ComputePipeline,
    nodes: Buffer,
    edges: Buffer,
    params: Buffer,
    /// Size of each dimension, uploaded once.
    dimensions: Buffer,
    /// Position of the current chunk's first node.
    first_position: Buffer,
    /// Positions of the file's first and last node, uploaded once.
    shard_bounds: Buffer,
    /// What every node of the file was sent in the last tick.
    inbox: Buffer,
    /// What they are being sent in the tick that is running.
    next_inbox: Buffer,
    /// Signals to nodes of other shards, as the shader leaves them: a count, then records.
    outbox: Buffer,
    /// Signals the outbox has room for: every edge of a chunk, or none for a whole network.
    outbox_capacity: u32,
    /// Signals from other shards, on their way into `next_inbox`.
    incoming: Buffer,
    /// Sums over what the running tick made of the file (see `digest.rs`).
    digest: Buffer,
    /// The output of each node of the chunk in the tick it last ran, a word each.
    outputs: Buffer,
    /// What the current tick sent to other shards so far.
    sent: Vec<Sent>,
    loaded: Option<Loaded>,
    /// Whether the model changes edges in a tick (it has a `learn` function).
    learns: bool,
    /// The tick the next dispatch runs.
    tick_number: u64,
    gpu_time: Duration,
}

impl<'gpu> ChunkProcessor<'gpu> {
    /// Builds the pipelines of `model` and the buffers for chunks of `chunk_nodes` nodes of
    /// `shape`, with empty inboxes; the next tick is number `tick`. Fails if the buffers exceed
    /// the device's limits.
    pub fn try_new(
        gpu: &'gpu Gpu,
        shape: Shape,
        chunk_nodes: u64,
        model: &Model,
        tick: u64,
    ) -> Result<Self> {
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
        let edge_bytes = chunk_nodes
            .checked_mul(shape.edges_per_node)
            .and_then(|n| n.checked_mul(shape.edge_bytes()))
            .ok_or("chunk edge bytes overflow u64")?;
        // Compiled from the .wesl files with the model. Line numbers in shader diagnostics refer
        // to the generated WGSL.
        let overrides = [("WORKGROUP_SIZE", f64::from(WORKGROUP_SIZE))];
        // The shader is compiled for the number of dimensions this file's space uses.
        let used = shape.dimensions.count() as usize;
        let wgsl = model.wgsl_for(used as u64)?;
        let create = gpu.pipeline(&wgsl, "create", &overrides)?;
        let tick_pipeline = gpu.pipeline(&wgsl, "tick", &overrides)?;
        let deliver = gpu.pipeline(&wgsl, "deliver", &overrides)?;
        let seal = gpu.pipeline(&wgsl, "seal", &overrides)?;
        // Every edge of a chunk can lead to another shard; a whole network has no other.
        let outbox_capacity = if shape.shard == Shard::WHOLE {
            0
        } else {
            chunk_nodes
                .checked_mul(shape.edges_per_node)
                .and_then(|edges| u32::try_from(edges).ok())
                .ok_or("a chunk's edges don't fit the outbox: use a smaller --gpu-budget")?
        };
        let record_bytes = (outbox_record_words(used) * size_of::<u32>()) as u64;
        let outbox_bytes =
            (size_of::<u32>() as u64) + u64::from(outbox_capacity.max(1)) * record_bytes;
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
        Ok(Self {
            gpu,
            shape,
            chunk_nodes,
            create,
            tick: tick_pipeline,
            deliver,
            seal,
            nodes: gpu.storage(chunk_nodes * NODE_BYTES)?,
            edges: gpu.storage(edge_bytes)?,
            params,
            dimensions,
            first_position: gpu.storage(position_bytes)?,
            shard_bounds,
            inbox: inboxes("current")?,
            next_inbox: inboxes("next")?,
            outbox: gpu.storage(outbox_bytes)?,
            outbox_capacity,
            incoming: gpu.storage((INCOMING_CAPACITY * size_of::<Incoming>()) as u64)?,
            digest: gpu.storage(digest::buffer_bytes(shape.nodes))?,
            outputs: gpu.storage(chunk_nodes * OUTPUT_BYTES)?,
            sent: Vec::new(),
            loaded: None,
            learns: model.learns,
            tick_number: tick,
            gpu_time: Duration::ZERO,
        })
    }

    /// Checks that `node_bytes` and `edge_bytes` are the sizes of the records of a chunk that
    /// starts at `first_node`, and returns its node count.
    fn check(&self, first_node: u64, node_bytes: usize, edge_bytes: usize) -> Result<u64> {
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
    fn write_params(&self, chunk: Loaded) -> Result<()> {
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
        };
        self.gpu
            .queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        Ok(())
    }

    fn group_count(chunk: Loaded) -> u32 {
        let invocations = (chunk.count as u32).div_ceil(NODES_PER_INVOCATION);
        gpu::group_count(invocations, WORKGROUP_SIZE)
    }

    /// Fills `nodes` and `edges`, sized for the chunk `first_node..first_node + count`
    /// (`NODE_BYTES * count` and `edge_bytes * count * edges_per_node` bytes), with the records
    /// the model gives new nodes and edges. Adds the dispatch's GPU time to
    /// [`ChunkProcessor::gpu_time`].
    pub fn create(&mut self, first_node: u64, nodes: &mut [u8], edges: &mut [u8]) -> Result<()> {
        let count = self.check(first_node, nodes.len(), edges.len())?;
        let chunk = Loaded { first_node, count };
        // The shader writes every byte of the chunk's records, so nothing is uploaded.
        self.loaded = None;
        self.write_params(chunk)?;
        self.gpu_time += self.gpu.dispatch_bindings(
            &self.create,
            &[
                (0, &self.nodes),
                (1, &self.edges),
                (2, &self.params),
                (3, &self.dimensions),
                (4, &self.first_position),
            ],
            Self::group_count(chunk),
        )?;
        self.gpu.read_into(&self.nodes, nodes)?;
        self.gpu.read_into(&self.edges, edges)
    }

    /// Puts the records of the chunk `first_node..` on the GPU, for [`ChunkProcessor::run_tick`].
    pub fn upload(&mut self, first_node: u64, nodes: &[u8], edges: &[u8]) -> Result<()> {
        let count = self.check(first_node, nodes.len(), edges.len())?;
        self.loaded = None;
        self.gpu.upload(&self.nodes, nodes)?;
        self.gpu.upload(&self.edges, edges)?;
        self.loaded = Some(Loaded { first_node, count });
        Ok(())
    }

    /// Runs the current tick over the uploaded chunk: its nodes read their inboxes, and what
    /// they send is added to the next inboxes. Adds the dispatch's GPU time to
    /// [`ChunkProcessor::gpu_time`].
    pub fn run_tick(&mut self) -> Result<()> {
        let chunk = self.loaded.ok_or("no chunk was uploaded before the tick")?;
        self.write_params(chunk)?;
        self.gpu_time += self.gpu.dispatch_bindings(
            &self.tick,
            &[
                (0, &self.nodes),
                (1, &self.edges),
                (2, &self.params),
                (3, &self.dimensions),
                (4, &self.first_position),
                (5, &self.inbox),
                (6, &self.next_inbox),
                (7, &self.shard_bounds),
                (8, &self.outbox),
                (10, &self.digest),
                (11, &self.outputs),
            ],
            Self::group_count(chunk),
        )?;
        self.drain_outbox()
    }

    /// Moves what the last dispatch sent to other shards from the GPU to `sent`, and empties
    /// the outbox for the next one.
    fn drain_outbox(&mut self) -> Result<()> {
        if self.outbox_capacity == 0 {
            return Ok(());
        }
        let mut count = [0u8; 4];
        self.gpu.read_into(&self.outbox, &mut count)?;
        let count = u32::from_le_bytes(count);
        if count == 0 {
            return Ok(());
        }
        if count > self.outbox_capacity {
            return Err(format!(
                "the GPU sent {count} signals to other shards from a chunk with {} edges",
                self.outbox_capacity
            )
            .into());
        }
        let used = self.shape.dimensions.count() as usize;
        let record_words = outbox_record_words(used);
        let words = 1 + count as usize * record_words;
        let mut bytes = vec![0u8; words * size_of::<u32>()];
        self.gpu.read_into(&self.outbox, &mut bytes)?;
        let words: Vec<u32> = bytemuck::pod_collect_to_vec(&bytes);
        for record in words[1..].chunks_exact(record_words) {
            let (position, signal) = record.split_at(used);
            let to = self.shape.dimensions.index_of(position).ok_or_else(|| {
                format!("an edge leads to {position:?}, which is outside the space")
            })?;
            self.sent.push(Sent {
                to,
                channel: signal[0],
                amount: signal[1] as i32,
            });
        }
        self.gpu.upload(&self.outbox, &[0u8; 4])
    }

    /// What the current tick sent to nodes of other shards so far, in no particular order;
    /// the list starts again empty.
    pub fn take_sent(&mut self) -> Vec<Sent> {
        mem::take(&mut self.sent)
    }

    /// Adds signals from other shards to what the nodes read in the next tick. Call it before
    /// [`ChunkProcessor::end_tick`] of the tick they were sent in.
    pub fn deliver(&mut self, signals: &[Incoming]) -> Result<()> {
        for batch in signals.chunks(INCOMING_CAPACITY) {
            self.gpu
                .upload(&self.incoming, bytemuck::cast_slice(batch))?;
            let params = Params {
                shard_nodes: self.shape.nodes as u32,
                incoming_count: batch.len() as u32,
                ..Params::zeroed()
            };
            self.gpu
                .queue
                .write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
            self.gpu_time += self.gpu.dispatch_bindings(
                &self.deliver,
                &[
                    (2, &self.params),
                    (6, &self.next_inbox),
                    (9, &self.incoming),
                ],
                gpu::group_count(batch.len() as u32, WORKGROUP_SIZE),
            )?;
        }
        Ok(())
    }

    /// The digest words of the tick that every chunk has just run: the blocks of the node
    /// records as the tick left them, then the blocks of what the file's own edges sent, then
    /// the blocks of the edge records, zeros unless the model learns (see `digest.rs`). Call it once per tick, after the last chunk and before
    /// [`ChunkProcessor::deliver`].
    pub fn seal(&mut self) -> Result<Vec<u32>> {
        let params = Params {
            shard_nodes: self.shape.nodes as u32,
            ..Params::zeroed()
        };
        self.gpu
            .queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        self.gpu_time += self.gpu.dispatch_bindings(
            &self.seal,
            &[(2, &self.params), (6, &self.next_inbox), (10, &self.digest)],
            gpu::group_count(self.shape.nodes as u32, WORKGROUP_SIZE),
        )?;
        let mut bytes = vec![0u8; digest::buffer_bytes(self.shape.nodes) as usize];
        self.gpu.read_into(&self.digest, &mut bytes)?;
        Ok(bytemuck::pod_collect_to_vec(&bytes))
    }

    /// Copies what the nodes were sent in the running tick so far into `inboxes`, sized as the
    /// file's inbox section.
    pub fn read_next_inboxes(&self, inboxes: &mut [u8]) -> Result<()> {
        if inboxes.len() as u64 != self.shape.inbox_section_bytes() {
            return Err(format!("{} bytes can't hold the inboxes", inboxes.len()).into());
        }
        self.gpu.read_into(&self.next_inbox, inboxes)
    }

    /// Replaces what the nodes were sent in the running tick: a result taken from another
    /// replica in place of this one's own.
    pub fn set_next_inboxes(&self, inboxes: &[u8]) -> Result<()> {
        if inboxes.len() as u64 != self.shape.inbox_section_bytes() {
            return Err(format!("{} bytes aren't the inboxes", inboxes.len()).into());
        }
        self.gpu.upload(&self.next_inbox, inboxes)
    }

    /// Whether a tick changes the edges too: the model learns.
    #[must_use]
    pub fn learns(&self) -> bool {
        self.learns
    }

    /// Copies the edge records of the uploaded chunk back into `edges`: what a model that
    /// learns made of them.
    pub fn read_edges(&self, edges: &mut [u8]) -> Result<()> {
        let chunk = self.loaded.ok_or("no chunk was uploaded before the read")?;
        let bytes = chunk.count * self.shape.edges_per_node * self.shape.edge_bytes();
        if edges.len() as u64 != bytes {
            return Err(format!(
                "{} bytes can't hold the edges of the {} nodes on the GPU",
                edges.len(),
                chunk.count
            )
            .into());
        }
        self.gpu.read_into(&self.edges, edges)
    }

    /// Copies the node records of the uploaded chunk back into `nodes`. Edges aren't changed by
    /// a tick, unless the model learns: see [`ChunkProcessor::read_edges`].
    pub fn read_nodes(&self, nodes: &mut [u8]) -> Result<()> {
        let chunk = self.loaded.ok_or("no chunk was uploaded before the read")?;
        if nodes.len() as u64 != chunk.count * NODE_BYTES {
            return Err(format!(
                "{} bytes can't hold the {} nodes on the GPU",
                nodes.len(),
                chunk.count
            )
            .into());
        }
        self.gpu.read_into(&self.nodes, nodes)
    }

    /// Copies the outputs of the uploaded chunk's nodes in the tick it last ran into `outputs`,
    /// [`OUTPUT_BYTES`] each: what the model's `neuron` returned, 0 for "sent nothing".
    pub fn read_outputs(&self, outputs: &mut [u8]) -> Result<()> {
        let chunk = self.loaded.ok_or("no chunk was uploaded before the read")?;
        if outputs.len() as u64 != chunk.count * OUTPUT_BYTES {
            return Err(format!(
                "{} bytes can't hold the outputs of the {} nodes on the GPU",
                outputs.len(),
                chunk.count
            )
            .into());
        }
        self.gpu.read_into(&self.outputs, outputs)
    }

    /// Runs the current tick over one chunk: uploads its records, dispatches, reads the nodes
    /// back into `nodes`, and checks that the shader reached every node (each version went up
    /// by one). For a model that doesn't learn: its edges stay as they are.
    pub fn tick_chunk(&mut self, first_node: u64, nodes: &mut [u8], edges: &[u8]) -> Result<()> {
        if self.learns {
            return Err("the model learns: its edges must be read back after a tick".into());
        }
        let before = versions(nodes);
        self.upload(first_node, nodes, edges)?;
        self.run_tick()?;
        self.read_nodes(nodes)?;
        check_versions(first_node, nodes, &before, 1)
    }

    /// [`ChunkProcessor::tick_chunk`] for any model: when it learns, the edges are read back
    /// into `edges` too.
    pub fn tick_chunk_learning(
        &mut self,
        first_node: u64,
        nodes: &mut [u8],
        edges: &mut [u8],
    ) -> Result<()> {
        let before = versions(nodes);
        self.upload(first_node, nodes, edges)?;
        self.run_tick()?;
        self.read_nodes(nodes)?;
        if self.learns {
            self.read_edges(edges)?;
        }
        check_versions(first_node, nodes, &before, 1)
    }

    /// Drops what the running tick did so far to the inboxes, the digest and the signals for
    /// other shards, so that it can run again from records the caller puts back.
    pub fn abandon_tick(&mut self) -> Result<()> {
        self.gpu.clear(&self.next_inbox)?;
        self.gpu.clear(&self.digest)?;
        self.sent.clear();
        Ok(())
    }

    /// Ends the tick, once every chunk has run it: what was sent becomes what the nodes read
    /// next, and the next inboxes start empty.
    pub fn end_tick(&mut self) -> Result<()> {
        mem::swap(&mut self.inbox, &mut self.next_inbox);
        self.gpu.clear(&self.next_inbox)?;
        self.gpu.clear(&self.digest)?;
        self.tick_number += 1;
        Ok(())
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

    /// Sets what the nodes read in the next tick: the file's inbox section.
    pub fn set_inboxes(&self, inboxes: &[u8]) -> Result<()> {
        if inboxes.len() as u64 != self.shape.inbox_section_bytes() {
            return Err(format!(
                "{} inbox bytes for {} nodes × {} channels",
                inboxes.len(),
                self.shape.nodes,
                self.shape.channels
            )
            .into());
        }
        self.gpu.upload(&self.inbox, inboxes)
    }

    /// Copies what the nodes read in the next tick into `inboxes`, sized as the file's inbox
    /// section.
    pub fn read_inboxes(&self, inboxes: &mut [u8]) -> Result<()> {
        if inboxes.len() as u64 != self.shape.inbox_section_bytes() {
            return Err(format!("{} bytes can't hold the inboxes", inboxes.len()).into());
        }
        self.gpu.read_into(&self.inbox, inboxes)
    }

    /// Total GPU time of every dispatch so far (wall-clock time of each dispatch if the device
    /// has no timestamp queries).
    #[must_use]
    pub fn gpu_time(&self) -> Duration {
        self.gpu_time
    }
}

/// The version byte (the first) of each node record in `nodes`.
pub fn versions(nodes: &[u8]) -> Vec<u8> {
    nodes
        .chunks_exact(NODE_BYTES as usize)
        .map(|record| record[0])
        .collect()
}

/// Checks that the shader reached every node: each version went up by `ticks` (wrapping) from
/// `before`. `first` is the index of the first node, for the error message.
pub fn check_versions(first: u64, nodes: &[u8], before: &[u8], ticks: u64) -> Result<()> {
    let after = versions(nodes);
    let step = ticks as u8;
    let bad = after
        .iter()
        .zip(before)
        .position(|(&after, &before)| after != before.wrapping_add(step));
    match bad {
        Some(k) => Err(format!(
            "node {}: the GPU didn't run the tick for it (version {} after {})",
            first + k as u64,
            after[k],
            before[k]
        )
        .into()),
        None => Ok(()),
    }
}

/// A model for tests whose results have a closed form; the file says what it does.
#[cfg(test)]
pub const TEST_MODEL: &str = include_str!("../tests/models/ring.wesl");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::Dimensions;

    const NODE: usize = NODE_BYTES as usize;
    /// An edge of the 3-dimensional [`shape`]: version, 3 coordinates, 5 info bytes.
    const EDGE: usize = 12;
    const NODES: usize = 1001;

    /// 7 × 11 × 13 = 1001 nodes, 3 edges per node, two channels as [`TEST_MODEL`] has.
    fn shape() -> Shape {
        Shape::try_new(Dimensions::try_new(&[7, 11, 13]).unwrap(), 3)
            .and_then(|shape| shape.with_model(2, 0))
            .expect("shape")
    }

    fn model() -> Model {
        Model::from_source(TEST_MODEL, "test model").expect("test model")
    }

    fn i32_at(bytes: &[u8], at: usize) -> i32 {
        i32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
    }

    /// The whole network after `ticks` ticks, run in chunks of `chunk` nodes: node records, edge
    /// records and inboxes.
    fn run(gpu: &Gpu, chunk: usize, ticks: u64) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let shape = shape();
        let mut processor =
            ChunkProcessor::try_new(gpu, shape, chunk as u64, &model(), 0).expect("processor");
        let mut nodes = vec![0xAAu8; NODES * NODE];
        let mut edges = vec![0xAAu8; NODES * 3 * EDGE];
        let starts: Vec<usize> = (0..NODES).step_by(chunk).collect();
        for &start in &starts {
            let end = (start + chunk).min(NODES);
            processor
                .create(
                    start as u64,
                    &mut nodes[start * NODE..end * NODE],
                    &mut edges[start * 3 * EDGE..end * 3 * EDGE],
                )
                .expect("create");
        }
        for _ in 0..ticks {
            for &start in &starts {
                let end = (start + chunk).min(NODES);
                processor
                    .tick_chunk(
                        start as u64,
                        &mut nodes[start * NODE..end * NODE],
                        &edges[start * 3 * EDGE..end * 3 * EDGE],
                    )
                    .expect("tick");
            }
            processor.end_tick().expect("end of tick");
        }
        assert_eq!(processor.tick(), ticks);
        let mut inboxes = vec![0u8; NODES * 2 * 4];
        processor.read_inboxes(&mut inboxes).expect("inboxes");
        (nodes, edges, inboxes)
    }

    #[test]
    fn create_writes_what_the_model_gives() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let (nodes, edges, inboxes) = run(&gpu, NODES, 0);
        assert!(nodes.iter().all(|&b| b == 0), "new nodes aren't zero");
        assert!(inboxes.iter().all(|&b| b == 0), "new inboxes aren't zero");
        let dimensions = shape().dimensions;
        for (s, record) in edges.chunks_exact(EDGE).enumerate() {
            let (node, index) = (s / 3, s % 3);
            let to = dimensions.position(((node + index + 1) % NODES) as u64);
            let mut expected = vec![0u8; EDGE];
            for d in 0..3 {
                expected[1 + 2 * d..3 + 2 * d].copy_from_slice(&(to[d] as u16).to_le_bytes());
            }
            expected[7] = index as u8 + 1;
            assert_eq!(record, expected, "edge {index} of node {node}");
        }
    }

    #[test]
    fn every_node_reads_what_its_incoming_edges_sent_one_tick_later() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        for ticks in 1..=3u64 {
            let (nodes, _, inboxes) = run(&gpu, NODES, ticks);
            // Edges 0 and 2 send 1 and 3 on channel 0, edge 1 sends 2 on channel 1; nothing had
            // been sent before the first tick.
            let (zero, one) = if ticks == 1 { (0, 0) } else { (4, 2) };
            for (n, record) in nodes.chunks_exact(NODE).enumerate() {
                assert_eq!(record[0], ticks as u8, "version of node {n}");
                let info = &record[1..];
                assert_eq!(i32_at(info, 0), zero, "channel 0 of node {n}");
                assert_eq!(i32_at(info, 4), one, "channel 1 of node {n}");
                assert_eq!(i32_at(info, 8), 4 * (ticks as i32 - 1), "sum of node {n}");
                assert_eq!(i32_at(info, 12), ticks as i32 - 1, "tick of node {n}");
            }
            // What was sent in the last tick waits in the inboxes.
            for (n, inbox) in inboxes.chunks_exact(8).enumerate() {
                assert_eq!((i32_at(inbox, 0), i32_at(inbox, 4)), (4, 2), "inbox {n}");
            }
        }
    }

    #[test]
    fn chunks_of_any_size_give_the_same_bytes() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let whole = run(&gpu, NODES, 3);
        for chunk in [96, 500, 4] {
            assert!(run(&gpu, chunk, 3) == whole, "chunks of {chunk} differ");
        }
    }

    #[test]
    fn the_gpu_digest_of_every_tick_is_the_hosts_in_any_chunks() {
        digests_match(&Model::load(None).expect("built-in model"));
    }

    #[test]
    fn the_gpu_digest_covers_the_synapses_of_a_model_that_learns() {
        let source = include_str!("../tests/models/hebb.wesl");
        digests_match(&Model::from_source(source, "hebb").expect("learning model"));
    }

    fn digests_match(model: &Model) {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let dimensions = Dimensions::try_new(&[16, 16, 9]).unwrap();
        let shape = Shape::try_new(dimensions, 3).expect("shape");
        let count = shape.nodes as usize;
        let mut results: Vec<Vec<Vec<u32>>> = Vec::new();
        for chunk in [count, 1000, 96] {
            let mut processor =
                ChunkProcessor::try_new(&gpu, shape, chunk as u64, model, 0).expect("processor");
            let mut nodes = vec![0u8; count * NODE];
            let mut edges = vec![0u8; count * 3 * EDGE];
            let starts: Vec<usize> = (0..count).step_by(chunk).collect();
            for &start in &starts {
                let end = (start + chunk).min(count);
                processor
                    .create(
                        start as u64,
                        &mut nodes[start * NODE..end * NODE],
                        &mut edges[start * 3 * EDGE..end * 3 * EDGE],
                    )
                    .expect("create");
            }
            let mut ticks: Vec<Vec<u32>> = Vec::new();
            for tick in 0..6 {
                for &start in &starts {
                    let end = (start + chunk).min(count);
                    processor
                        .tick_chunk_learning(
                            start as u64,
                            &mut nodes[start * NODE..end * NODE],
                            &mut edges[start * 3 * EDGE..end * 3 * EDGE],
                        )
                        .expect("tick");
                }
                let words = processor.seal().expect("seal");
                let mut sent = vec![0u8; count * 4];
                processor.read_next_inboxes(&mut sent).expect("inboxes");
                let mut expected = digest::node_words(&nodes);
                expected.extend(digest::inbox_words(&sent, 1));
                if model.learns {
                    expected.extend(digest::edge_words(&edges, 3, EDGE as u64));
                } else {
                    expected.resize(expected.len() * 3 / 2, 0);
                }
                assert_eq!(words, expected, "tick {tick} in chunks of {chunk}");
                ticks.push(words);
                processor.end_tick().expect("end of tick");
            }
            assert_ne!(ticks[4], ticks[5], "two ticks with the same digest");
            results.push(ticks);
        }
        assert!(results.windows(2).all(|pair| pair[0] == pair[1]));
    }

    #[test]
    fn the_built_in_model_gives_the_same_bytes_in_any_chunks() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let model = Model::load(None).expect("built-in model");
        let shape = Shape::try_new(Dimensions::try_new(&[7, 11, 13]).unwrap(), 3).expect("shape");
        let mut results: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
        for chunk in [NODES, 96] {
            let mut processor =
                ChunkProcessor::try_new(&gpu, shape, chunk as u64, &model, 0).expect("processor");
            let mut nodes = vec![0u8; NODES * NODE];
            let mut edges = vec![0u8; NODES * 3 * EDGE];
            for round in 0..=4 {
                for start in (0..NODES).step_by(chunk) {
                    let end = (start + chunk).min(NODES);
                    let node_bytes = &mut nodes[start * NODE..end * NODE];
                    let edge_bytes = &mut edges[start * 3 * EDGE..end * 3 * EDGE];
                    if round == 0 {
                        processor.create(start as u64, node_bytes, edge_bytes)
                    } else {
                        processor.tick_chunk(start as u64, node_bytes, edge_bytes)
                    }
                    .expect("step");
                }
                if round > 0 {
                    processor.end_tick().expect("end of tick");
                }
            }
            let mut inboxes = vec![0u8; NODES * 4];
            processor.read_inboxes(&mut inboxes).expect("inboxes");
            assert!(
                inboxes.iter().any(|&b| b != 0),
                "no neuron fired in 4 ticks"
            );
            nodes.extend_from_slice(&inboxes);
            results.push((nodes, edges));
        }
        assert!(results[0] == results[1], "chunking changed the result");
    }

    #[test]
    fn a_tick_on_the_gpu_alone_needs_no_upload_between_ticks() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let (expected, edges, expected_inboxes) = run(&gpu, NODES, 3);
        let mut processor =
            ChunkProcessor::try_new(&gpu, shape(), NODES as u64, &model(), 0).expect("processor");
        let mut nodes = vec![0u8; NODES * NODE];
        processor.upload(0, &nodes, &edges).expect("upload");
        for _ in 0..3 {
            processor.run_tick().expect("tick");
            processor.end_tick().expect("end of tick");
        }
        processor.read_nodes(&mut nodes).expect("read");
        let mut inboxes = vec![0u8; NODES * 8];
        processor.read_inboxes(&mut inboxes).expect("inboxes");
        assert!(nodes == expected, "nodes differ");
        assert!(inboxes == expected_inboxes, "inboxes differ");
    }

    #[test]
    fn inboxes_set_by_the_host_are_read_in_the_next_tick() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let (mut nodes, edges, _) = run(&gpu, NODES, 0);
        let mut processor =
            ChunkProcessor::try_new(&gpu, shape(), NODES as u64, &model(), 7).expect("processor");
        let mut inboxes = vec![0u8; NODES * 8];
        for (n, inbox) in inboxes.chunks_exact_mut(8).enumerate() {
            inbox[..4].copy_from_slice(&(n as i32 - 500).to_le_bytes());
            inbox[4..].copy_from_slice(&(-(n as i32)).to_le_bytes());
        }
        processor.set_inboxes(&inboxes).expect("set");
        processor.tick_chunk(0, &mut nodes, &edges).expect("tick");
        for (n, record) in nodes.chunks_exact(NODE).enumerate() {
            let info = &record[1..];
            assert_eq!(i32_at(info, 0), n as i32 - 500, "channel 0 of node {n}");
            assert_eq!(i32_at(info, 4), -(n as i32), "channel 1 of node {n}");
            assert_eq!(i32_at(info, 12), 7, "tick of node {n}");
        }
    }

    #[test]
    fn rejects_chunks_that_dont_fit() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let mut processor =
            ChunkProcessor::try_new(&gpu, shape(), 8, &model(), 0).expect("processor");
        let mut edges = vec![0u8; 9 * 3 * EDGE];
        let err = processor
            .create(0, &mut [0u8; 9 * NODE], &mut edges)
            .unwrap_err()
            .to_string();
        assert!(err.contains("at most 8 per chunk"), "{err}");
        let edges = vec![0u8; 2 * 3 * EDGE];
        assert!(
            processor
                .tick_chunk(1000, &mut [0u8; 2 * NODE], &edges)
                .is_err(),
            "chunk runs past the last node"
        );
        assert!(processor.run_tick().is_err(), "nothing was uploaded");
    }

    #[test]
    fn upload_and_read_pad_odd_lengths() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let buffer = gpu.storage(16).expect("buffer");
        let data: Vec<u8> = (1..=14).collect();
        gpu.upload(&buffer, &data).expect("upload");
        let mut out = vec![0u8; 14];
        gpu.read_into(&buffer, &mut out).expect("read");
        assert_eq!(out, data);
    }
}
