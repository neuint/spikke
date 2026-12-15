//! Command-line parsing: turns the argument list into a [`Command`], without touching the disk.
//!
//! In reading order:
//!
//! - `command`: `Command`, what the user asked for.
//! - `parse`: `parse`: the flags are read, then the words that are left say which command.
//! - `flags`: the first pass: every flag with its value, each given once.
//! - `job`: the commands that create a file or run ticks, and which flags apply to each.
//! - `network`: `create`, `run` and `sync NETWORK`, the commands that take a network file.
//! - `values`: the values of flags: each given once, and counts.

mod command;
mod flags;
mod job;
mod network;
mod parse;
#[cfg(test)]
mod testing;
mod values;

pub use command::Command;
pub use parse::parse;
