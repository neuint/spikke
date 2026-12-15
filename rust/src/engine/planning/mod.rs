//! From what the user asked to the plan of a run: the budgets, the chunks of one file or of
//! the parts run together, and the checks made before anything is read or written.
//!
//! In reading order:
//!
//! - `setup`: what a run of one file starts with: its model, the GPU and the plan.
//! - `budgets`: the budgets of a run, and the lists' share of them.
//! - `one_file`: the plan of a run of one file.
//! - `parts`: the plans of the parts of a network run together.
//! - `disk`: free disk space, checked before a file is created or overwritten.

mod budgets;
mod disk;
mod one_file;
mod parts;
mod setup;

pub use budgets::{check_lists_fit_ram, chunk_budgets, section_cap};
pub use disk::{check_disk_to_overwrite, check_free_disk};
pub use one_file::plan_file;
pub use parts::{kept_parts, plan_parts};
pub use setup::{Setup, load_model_of};
