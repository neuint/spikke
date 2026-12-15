//! A network file where it is on disk: the file read, the paths it names from its own folder,
//! and which replica of it a machine is.
//!
//! - `on_disk`: `OnDisk`, a network file read from a path: its shard files, and the options a
//!   machine runs with (`read`).
//! - `selection`: `Selection`, what the command line says of which replica this machine is.
//! - `own_replica`: `OwnReplica`, the replica a machine is: found by its key, its name or its
//!   shard, with its key pair, its file and what it runs with.

mod on_disk;
mod own_replica;
mod selection;

pub use on_disk::{OnDisk, read};
pub use own_replica::OwnReplica;
pub use selection::Selection;
