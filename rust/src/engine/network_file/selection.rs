//! What the command line says of which replica of a network file this machine is.

use std::path::PathBuf;

/// Which replica of a network file a machine is, as far as the command line says: any of the
/// three finds it, and those given must agree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// The number of its shard (`--shard K`).
    pub shard: Option<u32>,
    /// Its name in the file (`--replica NAME`).
    pub replica: Option<String>,
    /// Its key pair (`--identity FILE`).
    pub identity: Option<PathBuf>,
}
