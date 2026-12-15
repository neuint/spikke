//! What a run of one process shows the monitor of its machine while it runs: where it is, and
//! its records between two ticks. It answers on the socket of its file (`engine/live`), with the
//! requests a replica answers (`Shared::live` in `commands/replica`).
//!
//! Every request reads. A view of the records is a copy the run makes between two ticks, and
//! only while the monitor asks, so the monitor never sees half a tick and costs a run that
//! nobody looks at nothing. A run in the `file` tier makes none: its records are in the file,
//! which is whole only between two ticks.
//!
//! Its modules:
//!
//! - `watcher`: `Watch`: what a run keeps for the monitor, tick by tick.
//! - `view`: the phase a run is in, and a view of its records between two ticks.
//! - `answering`: the monitor answered from what the run kept.

mod answering;
mod view;
mod watcher;

pub use answering::serving;
pub use view::{Phase, View};
pub use watcher::Watch;
