//! Running a graph on this machine: the parts every command that touches a graph file or the
//! GPU is built from. Each does one job on one file or one chunk; the order they are called in
//! is the command's.
//!
//! From the start of a run to the end of a tick:
//!
//! - `options`: what the user asked of a run: budgets, adapter, model, feeds.
//! - `network_file`: a network file on disk: its shard files and what a machine runs with.
//! - `graph_file`: an open graph file: its sections, status flag and lock.
//! - `planning`: the budgets and the plan of a run, and the checks before it starts.
//! - `sections`: the sections between the file and RAM, a slice at a time.
//! - `chunk_processor`: the GPU steps for one chunk, and the inboxes of the whole file.
//! - `barrier`: what the host does between the last dispatch of a tick and its end: signals
//!   routed, edits applied, lists moved.
//! - `inputs`: signals from outside (`--input`).
//! - `socket_io`: the WebSocket of a run of one process: live signals in, outputs out.
//! - `recorder`: recordings of a run (`--record`, `--record-outputs`).
//! - `report`: what a run prints about itself.
//! - `watch`: what a run of one process shows the monitor of its machine.
//! - `live`: the socket a run answers that monitor on, and the history it leaves for it.
//! - `shader_tests`: GPU tests of the shader helpers (test builds only).

pub mod barrier;
pub mod chunk_processor;
pub mod graph_file;
pub mod inputs;
pub mod live;
pub mod network_file;
pub mod options;
pub mod planning;
pub mod recorder;
pub mod report;
pub mod sections;
#[cfg(test)]
pub mod shader_tests;
pub mod socket_io;
#[cfg(test)]
pub mod testing;
pub mod watch;
