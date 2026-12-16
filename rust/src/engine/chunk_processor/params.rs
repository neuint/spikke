//! What the host and the shader agree on: the constants the pipelines are built with, the
//! params uniform, and the records they exchange.

use bytemuck::{Pod, Zeroable};

pub(super) const WORKGROUP_SIZE: u32 = 256;

/// Nodes one shader invocation handles; `NEURONS_PER_INVOCATION` in `shaders/core/constants.wesl`.
pub const NODES_PER_INVOCATION: u32 = 4;

/// Bytes of a node's output in a tick: one little-endian u32.
pub const OUTPUT_BYTES: u64 = 4;

/// Records one `deliver` dispatch takes: 3 MiB of the GPU.
pub(super) const INCOMING_CAPACITY: usize = 1 << 18;

/// Storage buffers the `tick` entry point binds: every binding of `shaders/core/bindings.wesl` it uses
/// but the uniform `params` (0, 1, 3 to 8, 10 to 13, and 15 to 17). A debug build checks it
/// against what [`ChunkProcessor::run_tick`] binds.
pub(super) const TICK_STORAGE_BUFFERS: u32 = 15;

/// The binding of the uniform `params` in `shaders/core/bindings.wesl`: the one buffer of `tick` that
/// isn't a storage buffer.
pub(super) const PARAMS_BINDING: u32 = 2;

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

/// Shader parameters; field for field the WGSL `Params` struct in `shaders/core/structs.wesl`.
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
    /// The first entry of `changed` a `gather` dispatch copies.
    pub changed_first: u32,
    /// The entries of `changed` it copies.
    pub changed_count: u32,
    /// Edits the edit outbox has room for.
    pub edit_capacity: u32,
    /// Synapses the connect outbox has room for.
    pub connect_capacity: u32,
}

/// A model for tests whose results have a closed form; the file says what it does.
#[cfg(test)]
pub const TEST_MODEL: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/models/ring.wesl"
));
