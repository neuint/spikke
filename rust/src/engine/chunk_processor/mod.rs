//! GPU steps for one chunk of consecutive nodes: `create` fills the chunk's records from the
//! model, `tick` advances its nodes by one tick. The inboxes of every node of the file stay on
//! the GPU for the whole run: what the nodes were sent in the last tick, and what they are being
//! sent in this one.
//!
//! In reading order:
//!
//! - `processor`: `ChunkProcessor`: the pipelines and buffers of one run.
//! - `construct`: building one: every size checked against the GPU's limits first.
//! - `params`: what the host and the shader agree on: constants, the params uniform, records.
//! - `create`: the steps that make a new file.
//! - `tick`: a tick of one chunk, and the end of a tick.
//! - `views`: the view buffer of the chunk's lists.
//! - `changed`: the synapses a tick changed, gathered in batches.
//! - `outboxes`: what a dispatch leaves for the host: signals, edits, connects, moves.
//! - `inboxes`: the inboxes of the whole file.
//! - `readback`: a chunk's records and outputs read back.

mod changed;
mod construct;
mod create;
mod inboxes;
mod outboxes;
mod params;
mod processor;
mod readback;
#[cfg(test)]
mod testing;
mod tick;
mod views;

pub use params::{Incoming, OUTPUT_BYTES, Sent};
#[cfg(test)]
pub use params::{NODES_PER_INVOCATION, Params};
pub use processor::ChunkProcessor;
