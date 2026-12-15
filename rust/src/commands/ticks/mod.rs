//! `spikke PATH… --ticks N`: runs ticks of one graph file in place, or of all the parts of a
//! network together.
//!
//! In reading order:
//!
//! - `one_file`: the command for one file: checks, the plan, then the ticks.
//! - `tick_run`: what the tick loops of one run share: the processor, and the feeds.
//! - `in_ram`: the ticks of a file held in RAM (`gpu` and `ram` tiers).
//! - `in_file`: the ticks of a file that stays on disk (`file` tier).
//! - `overwrite`: writing over the file: "being written" first, complete after the last sync.
//! - `shards`: the command for the parts of a network together: checks, the plans, loading.
//! - `part`: one part of a network in such a run.
//! - `finish_shards`: the ticks of loaded parts, and writing their files.
//! - `tick_parts`: the ticks of the parts, with the barrier after each.
//! - `part_tick`: one tick of every part, before its barrier.
//! - `parts_barrier`: the barrier of a tick of the parts: signals, edits, lists, then its end.

mod finish_shards;
mod in_file;
mod in_ram;
mod one_file;
mod overwrite;
mod part;
mod part_tick;
mod parts_barrier;
mod shards;
mod tick_parts;
mod tick_run;

pub use one_file::run_ticks;
pub use shards::run_shards;
