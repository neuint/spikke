//! The rules of spikke, in memory: what a graph file holds, how a run is planned, what the
//! incoming lists are, how replicas agree. Nothing here opens a graph file or uses the GPU
//! (`model` reads and compiles the model's source), so all of it is tested without either.
//!
//! Its modules:
//!
//! - `format`: the file's layout: header, sections, the space and its positions, shards.
//! - `model`: a model and its set-up files, compiled with the framework's shaders.
//! - `plan`: the tier and the chunk size of a run, from the shape, the lists, the GPU's limits
//!   and the budgets.
//! - `synapse_target`: the incoming lists: layout, the changes of a barrier, compaction, views.
//! - `edit`: the edits of synapses that neurons ask for, in the order they apply.
//! - `edge_changes`: which edge records changed since the file was last written.
//! - `digest`: the digest words of a tick computed on the host, as the shader computes them.
//! - `socket_messages`: what a run's socket and its clients say: the hello, the signals a
//!   client sends, and the outputs of a tick (`OutputFrame`).
//! - `vote`: signed votes and the commit rule.
//! - `manifest`: who runs which shard of a run, and the quorums.
//! - `node_set`: neurons a network file names, as runs of consecutive nodes in the order
//!   written.
//! - `balance`: what a replica finds out about the balance of its run from the times of its
//!   ticks: a shard that is too large or too small, a replica slower than its group.
//! - `events`: what happened in a run, for the monitor's page.
//! - `traffic`: what a replica exchanged with the others, for the monitor's page.

pub mod balance;
pub mod digest;
pub mod edge_changes;
pub mod edit;
pub mod events;
pub mod format;
pub mod manifest;
pub mod model;
pub mod node_set;
pub mod plan;
pub mod socket_messages;
pub mod synapse_target;
pub mod traffic;
pub mod vote;
