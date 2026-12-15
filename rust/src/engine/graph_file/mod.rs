//! Positioned reads and writes of a graph file's sections and status flag.
//!
//! Offsets passed to [`GraphFile::read_at`] and [`GraphFile::write_at`] are relative to the start
//! of a section. Unix only (`FileExt`).
//!
//! Its modules:
//!
//! - `file`: `GraphFile`: reads and writes of a section, the status flag, fsync.
//! - `open`: creating and opening one: the lock, and the header checked first.
//! - `section`: the sections of a graph file.
//! - `parts`: the files of one network: all its parts, at the same tick.

mod file;
mod open;
mod parts;
mod section;
#[cfg(test)]
mod testing;

pub use file::GraphFile;
pub use parts::check_parts;
pub use section::Section;
