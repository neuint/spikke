//! The machine under spikke: what knows nothing of graphs. Every other layer builds on it, and
//! it names none of them.
//!
//! Its modules:
//!
//! - `error`: the `Result` every fallible step returns.
//! - `gpu`: the WebGPU device: adapters, buffers, pipelines, timed dispatches.
//! - `link`: the encrypted link between machines (TLS 1.3, pinned keys).
//! - `identity`: a machine's Ed25519 key pair.
//! - `interrupt`: Ctrl-C: the stop flag, and the file a second Ctrl-C cleans up or reports.
//! - `pause`: a wait that its caller can end early and use (`--delay`).
//! - `progress`: progress bars and byte formatting.
//! - `system`: total RAM, free disk space, random bytes.
//! - `hash`: SHA-256.
//! - `size`: byte counts as `usize`.
//! - `websocket`: a WebSocket server on this machine whose clients send what a run takes and
//!   get its newest message, never holding it up.

pub mod error;
pub mod gpu;
pub mod hash;
pub mod identity;
pub mod interrupt;
pub mod link;
pub mod pause;
pub mod progress;
pub mod size;
pub mod system;
pub mod websocket;
