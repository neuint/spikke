//! Storage tier and chunk planning.
//!
//! Pure arithmetic, no I/O: given the graph shape, the GPU limits and the
//! memory budgets, decide where the data lives (GPU, RAM or file) and how many
//! nodes go in each GPU chunk.
//!
//! In reading order:
//!
//! - `planner`: `plan`: the tier and the chunk size of a file.
//! - `refusal`: what a plan says when no chunk of one node fits.
//! - `tier`: what a plan decides.
//! - `budgets`: the RAM and GPU budgets of a run.
//! - `asks`: what a model asks of a run.
//! - `node_bytes`: what one node of a chunk costs, on the GPU and on the host.
//! - `chunks`: the largest chunk a budget holds, and the view buffer of its lists.
//! - `barrier`: what the barriers of a run hold of the lists in RAM.
//! - `list_room`: the room a run keeps for its lists.

mod asks;
mod barrier;
mod budgets;
mod chunks;
mod list_room;
mod node_bytes;
mod planner;
mod refusal;
#[cfg(test)]
mod testing;
mod tier;

pub use asks::Asks;
pub use barrier::Barrier;
pub use budgets::{Budgets, default_ram_budget};
pub use chunks::{view_capacity, view_room};
pub use list_room::{
    KeptLists, SECTION_RESERVE, check_sections_in_ram, list_reserve, section_growth, section_room,
};
pub use node_bytes::{staging_record_words, staging_records};
pub use planner::{chunks_ram, plan};
pub use tier::{Plan, Tier};
