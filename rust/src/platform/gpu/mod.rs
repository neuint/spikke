//! Thin layer over `wgpu` (WebGPU) for the compute job: adapter and
//! device selection, compute pipeline creation with readable shader errors,
//! buffer helpers, and GPU-side timing of a dispatch.
//!
//! wgpu's API is asynchronous; this is a CLI, so every future is driven to
//! completion on the spot with `pollster::block_on`.
//!
//! Its modules:
//!
//! - `device`: one WebGPU device with its queue, and the error scopes.
//! - `adapters`: the adapters of this machine.
//! - `limits`: the limits that decide how large a buffer and a binding may be.
//! - `buffers`: creating buffers, uploading, reading back.
//! - `dispatch`: compute pipelines and timed dispatches.

mod adapters;
mod buffers;
mod device;
mod dispatch;
mod limits;

pub use adapters::print_adapters;
pub use device::Gpu;
pub use dispatch::group_count;
pub use limits::GpuLimits;
