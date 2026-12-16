//! The manifest of a run, read from the network file: what the network is (its space, its
//! edges, the neurons of every shard), which replicas compute which shard, where they listen,
//! which keys they prove, and how many of them must agree on a tick.
//!
//! Every machine of a run has the same file; the hash of what it says goes with every status,
//! so replicas with different files refuse each other. It is YAML, and the key decides what a
//! value is, never YAML's guess:
//!
//! ```yaml
//! network: 0000000000000abc     # the id of the shard files; follows from the file if left out
//! space: 64x64x16               # the space of the network
//! edges: 3                      # synapses of every neuron
//! model: models/ring.wesl       # the model's file, from this file's folder; the built-in one if left out
//! setup: [kinds.wesl]           # set-up files of a new network, one or a list
//! shards:                       # a count of equal shards, or an entry for each; 1 if left out
//!   - neurons: 40000            # this shard's neurons
//!     quorum: 2                 # a quorum of its own
//!   - {}                        # no number: it shares what the others leave
//! quorum: 1                     # equal results that commit a tick; 1 if left out
//! checkpoint: 1000              # ticks between writes of the files; only at the end if left out
//! log: 100                      # ticks whose votes and signals stay for replicas that are behind; 4 if left out
//! retries: 1                    # times a tick without a quorum is computed again; 0 if left out
//! from: 5000                    # only in a file that takes over a run under way: the tick it holds from
//! inputs: [0..64, 100]          # only without replicas: neurons a client may send signals to,
//! outputs: 4000..4096           # neurons whose outputs go to the clients after every tick,
//! socket: 127.0.0.1:9100        # and where the WebSocket listens (this machine only)
//! replicas:                     # none in a file that only describes a network to create
//!   - name: 0a
//!     shard: 0
//!     address: fra.example.net:7000
//!     key: ed25519:…
//!     file: data/p0.bin         # its machine's own, all optional: its shard file,
//!     identity: keys/0a.key     # the file of its key pair, where it listens when that
//!     listen: 0.0.0.0:7000      # isn't its address, the adapter, and the budgets, as
//!     adapter: intel            # the flags take them
//!     ram-budget: 48G
//!     gpu-budget: 8G
//! ```
//!
//! Its modules:
//!
//! - `live_io`: `LiveIo`, the `inputs` and `outputs` neurons of a run of one process and the
//!   socket they go through.
//! - `members`: a manifest once read: the network, its shards, replicas and quorums, and its
//!   hash.
//! - `network_file`: reading a network file, and refusing one that describes no network or a
//!   run that can't be.
//! - `reading`: what each kind of key of a network file takes, with the line in every refusal.
//! - `replicas`: the replicas a file lists, and the quorum of every shard.
//! - `own`: `Own`, what a replica's entry says of its own machine: its file, its key file,
//!   where it listens, its adapter and budgets, which no other replica need agree on.
//! - `shards`: the nodes each shard holds, from the sizes a network file gives, and the network
//!   id that follows from them.
//! - `yaml`: a YAML file as the text written: maps, lists and scalars with their lines.

mod live_io;
mod members;
mod network_file;
mod own;
mod reading;
mod replicas;
mod shards;
#[cfg(test)]
mod testing;
mod yaml;

pub use live_io::LiveIo;
pub use members::{Manifest, Replica};
pub use network_file::NetworkFile;
