//! The barrier of a tick: what the host does once every part has run it and before it ends.
//! The signals between parts are summed, the edits of synapses applied, and the incoming lists
//! follow the synapses that moved or were added.
//!
//! Its modules:
//!
//! - `route`: what a tick asked for, sorted out to the parts being run.
//! - `edits`: the edits applied to the edge records, in RAM or in the file.
//! - `lists`: the lists follow the synapses that moved; lists that outgrow their room end
//!   the run.

mod edits;
mod lists;
mod route;

pub use edits::{apply_edits_in_file, apply_edits_in_ram};
pub use lists::{Outgrown, fit_lists, move_lists, outgrown, outgrown_lists, upload_lists};
pub use route::{destination_changes, route, route_barrier};
