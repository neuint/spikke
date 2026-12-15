//! The node, edge and `synapseTarget` sections between a graph file and RAM: read and written a
//! slice at a time, so the progress bars move and a Ctrl-C is noticed.
//!
//! Its modules:
//!
//! - `slices`: sliced reads and writes of a section, with progress and Ctrl-C.
//! - `chunk`: one chunk of the node and edge sections.
//! - `in_ram`: both sections held in RAM: loaded, and written back.
//! - `targets`: the `synapseTarget` section: read and checked, written where it changed.

mod chunk;
mod in_ram;
mod slices;
mod targets;

pub use chunk::{ChunkBytes, Outcome, mark_changed, read_chunk, write_changed_edges, write_chunk};
pub use in_ram::{load_sections, write_sections};
pub use slices::{IO_SLICE_BYTES, Transfer, read_slices};
pub use targets::{read_targets, save_targets, write_list_changes, write_targets};
