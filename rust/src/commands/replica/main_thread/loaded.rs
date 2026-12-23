//! What the run on the main thread starts from: the shard as the command loaded it, and the
//! queues of this replica's votes.

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use crate::commands::replica::client::Client;
use crate::commands::replica::main_thread::balance::Balance;
use crate::commands::replica::main_thread::replica_run::{Feeds, ReplicaRun};
use crate::domain::balance::WINDOW;
use crate::domain::edge_changes::EdgeChanges;
use crate::domain::edge_target::EdgeTargets;
use crate::domain::plan::Plan;
use crate::engine::chunk_processor::{ChunkProcessor, OUTPUT_BYTES};
use crate::engine::graph_file::GraphFile;
use crate::platform::identity::Identity;
use crate::platform::interrupt::Interrupt;
use crate::platform::size;

/// A shard as the command loaded it for a run: its file, its plan, its lists and its records.
pub struct Loaded<'gpu> {
    pub file: GraphFile,
    pub plan: Plan,
    pub processor: ChunkProcessor<'gpu>,
    pub targets: EdgeTargets,
    /// The most bytes `targets` may take in the run (`planning::section_cap`).
    pub section_cap: u64,
    /// The longest lists the run takes from another replica (`Client::lists_bound`).
    pub lists_bound: u64,
    /// The records, empty in the `file` tier.
    pub nodes: Vec<u8>,
    pub edges: Vec<u8>,
    /// Whether the records stay in the file (the `file` tier).
    pub in_file: bool,
    /// Whether the whole shard is one chunk that stays on the GPU.
    pub resident: bool,
    pub low_disk: bool,
    pub feeds: Feeds,
}

/// The queues of this replica's votes, each emptied by a thread of its own.
pub struct VoteQueues {
    /// One queue per other replica.
    pub senders: Vec<(String, Sender<Arc<Vec<u8>>>)>,
    /// Where a queue for a replica that a new manifest adds goes, to get its thread.
    pub pushers: Sender<(String, Receiver<Arc<Vec<u8>>>)>,
}

impl<'a> ReplicaRun<'a> {
    /// The run as it starts: the shard as `loaded`, at the tick its file holds, with nothing
    /// computed or voted for yet. `manifest_path` is the manifest the replica was started with.
    pub fn new(
        client: Client<'a>,
        loaded: Loaded<'a>,
        votes: VoteQueues,
        manifest_path: &Path,
        identity: &'a Identity,
        interrupt: &'a Interrupt,
    ) -> Self {
        let Loaded {
            file,
            plan,
            processor,
            targets,
            section_cap,
            lists_bound: _,
            nodes,
            edges,
            in_file,
            resident,
            low_disk,
            feeds,
        } = loaded;
        let shape = client.shared.shape;
        let ranges = client.shared.manifest().ranges().to_vec();
        let first_tick = file.tick();
        let changes = EdgeChanges::new(if in_file {
            plan.chunk_nodes * shape.edges_per_node
        } else {
            shape.edge_count()
        });
        ReplicaRun {
            client,
            pushers: votes.pushers,
            manifest_path: manifest_path.to_path_buf(),
            refused: None,
            identity,
            interrupt,
            file,
            plan,
            processor,
            targets,
            section_cap,
            targets_hash: None,
            outgrown: None,
            outgrown_at: None,
            nodes,
            edges,
            changes,
            in_file,
            file_whole: true,
            resident,
            ranges,
            senders: votes.senders,
            result: None,
            stop_requested: false,
            pace: Duration::ZERO,
            delay: None,
            lie_from: None,
            fault_at: None,
            target_fault_at: None,
            attempt: 0,
            voted: None,
            own_digest: None,
            dropped_edits: 0,
            frontier: first_tick,
            rejoining: false,
            replaying: false,
            before: None,
            words: None,
            written: first_tick,
            low_disk,
            outputs: vec![0u8; size::to_usize(shape.nodes * OUTPUT_BYTES)],
            outputs_of: None,
            feeds,
            balance: Balance::new(WINDOW),
        }
    }
}
