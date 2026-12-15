//! The top layer: the program as the user meets it. It turns the command line into a
//! `Command` and hands each command to `commands`; nothing here runs a tick or opens a file.
//!
//! The layers of the crate, each of which names only itself and those after it:
//! `app`, `commands`, `engine`, `domain`, `platform`.
//!
//! Its modules:
//!
//! - `cli`: the arguments as a `Command`, without touching the disk.
//! - `dispatch`: one call into `commands` for each `Command`.
//! - `usage`: the text of `spikke --help`.

pub mod cli;
pub mod dispatch;
pub mod usage;
