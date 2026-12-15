//! What the user asked for.

use std::path::PathBuf;

use crate::commands::key::KeyAction;
use crate::commands::monitor::LinkOptions;
use crate::commands::replica::ReplicaOptions;
use crate::domain::format::Shape;
use crate::engine::network_file::Selection;
use crate::engine::options::Options;

/// What the user asked for.
// A shape holds the size of every dimension a space can have; there is one command per run.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Print usage.
    Help,
    /// List the WebGPU adapters.
    Info,
    /// Create a new graph file of the given shape, filled in by the model.
    New {
        /// Space of the nodes, edges per node, and the shard to create (`--shard`). Its network
        /// id is 0 until the run fills it in.
        shape: Shape,
        /// The network this file is a part of (`--network`); `None` starts a new network.
        network: Option<u64>,
        /// File to create.
        out: PathBuf,
        /// Budgets.
        options: Options,
    },
    /// Create the shard files a network file describes.
    Create {
        /// The network file.
        network: PathBuf,
        /// The one file to create (`OUT`); `None` creates each shard where the file says.
        out: Option<PathBuf>,
        /// The shard to create, or the replica whose shard it is (`--shard`, `--replica`);
        /// neither creates every shard.
        selection: Selection,
        /// Budgets and adapter.
        options: Options,
    },
    /// Run ticks of an existing graph file, in place; or of several files, the shards of one
    /// network, together.
    Process {
        /// Files to overwrite: at least one.
        paths: Vec<PathBuf>,
        /// Ticks to run (`--ticks`).
        ticks: u64,
        /// Budgets and disk-space override.
        options: Options,
    },
    /// Serve the monitor's web page over graph files.
    Monitor {
        /// The files to show.
        paths: Vec<PathBuf>,
        /// Port to listen on (`--port`); 0 picks any free port.
        port: u16,
        /// One more origin whose pages may read the answers (`--dev-origin`): the web
        /// application's development server.
        dev_origin: Option<String>,
        /// This machine among its peers; `None` shows this machine's files only.
        link: Option<LinkOptions>,
    },
    /// Run ticks of this machine's shard as a replica of the run a network file describes.
    Replica {
        /// Ticks to run (`--ticks`).
        ticks: u64,
        /// Budgets and disk-space override.
        options: Options,
        /// The run, and which replica of it this process is.
        replica: ReplicaOptions,
    },
    /// Bring this machine's shard file to where the running replicas of its shard are.
    Sync {
        /// The run whose replicas are asked, and which replica's file is brought there.
        replica: ReplicaOptions,
    },
    /// Print the digest of a network's state.
    Digest {
        /// The whole network in one file, or every part of it.
        paths: Vec<PathBuf>,
    },
    /// Make or show a key pair.
    Key {
        /// What to do with the key file.
        action: KeyAction,
        /// The key file.
        path: PathBuf,
    },
}
