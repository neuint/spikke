//! The state behind the lock: votes and batches of the last ticks, where the run is, and the
//! result and view kept for others.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::sync::Arc;
use std::time::Instant;

use crate::commands::replica::shared::seen::Seen;
use crate::domain::events::Events;
use crate::domain::traffic::Traffic;
use crate::domain::vote::{Evidence, Tally};

/// The result of a tick as another replica can take it: the node and edge records after the
/// tick, what the shard's own edges sent in it, and the lists as they were when it started.
pub struct Snapshot {
    pub tick: u64,
    pub nodes: Vec<u8>,
    pub inboxes: Vec<u8>,
    pub edges: Vec<u8>,
    /// The `synapseTarget` section as it was when the tick started, which is as it is until the
    /// barrier: the lists the tick read.
    pub targets: Vec<u8>,
    /// The digest words of the result (`ChunkProcessor::seal`): who holds a state of its own
    /// compares them with its own, block by block, and takes only the blocks that differ.
    pub words: Vec<u32>,
    /// A replica in the `file` tier has no room for a copy of its records in RAM: `nodes`,
    /// `edges` and `targets` are empty, and the copy is this file, which has no name any more and
    /// goes when the snapshot does. The node section, then the edge section, then the lists.
    pub kept: Option<File>,
}

/// The shard between two ticks, for the monitor: the node records and the inboxes as a file
/// written then would hold them.
pub struct View {
    pub tick: u64,
    pub nodes: Vec<u8>,
    pub inboxes: Vec<u8>,
    /// The outputs of the nodes in the tick before `tick`, a u32 each, if this replica
    /// computed that tick: a result taken from another replica comes without them.
    pub outputs: Option<Vec<u8>>,
    pub edges: Vec<u8>,
}

/// What the monitor's page is told about the replica besides what changes.
pub struct About {
    pub tier: String,
    pub adapter: String,
}

/// What the main thread and the threads that answer the other replicas share.
#[derive(Default)]
pub struct State {
    pub tally: Tally,
    /// When the votes held came and the ticks were committed: what the balance of the run is
    /// measured from. Nothing about a tick is decided from it.
    pub seen: Seen,
    /// Batches by tick, sending shard and receiving shard: this replica's own, and those it
    /// took, which it can pass on.
    pub batches: BTreeMap<(u64, u32, u32), Arc<Vec<u8>>>,
    /// Ticks the network has been through, as far as this replica is.
    pub completed: u64,
    /// Whether the tick after `completed` is under way here.
    pub in_tick: bool,
    /// The tick count the run ends at, once the replicas agreed on a start.
    pub end: Option<u64>,
    pub phase: &'static str,
    pub snapshot: Option<Arc<Snapshot>>,
    pub snapshot_wanted: bool,
    pub view: Option<Arc<View>>,
    /// When the main thread last found `view` to be the state it is at.
    pub view_checked: Option<Instant>,
    /// When the monitor last asked for records.
    pub view_wanted: Option<Instant>,
    /// Since when this replica is asked not to start another tick.
    pub hold: Option<Instant>,
    /// The tick count every replica stops at, after a Ctrl-C on one of them or lists that
    /// outgrew their room: the highest any replica asked for.
    pub stop_at: Option<u64>,
    /// The shard whose lists outgrew the room its replicas' runs planned for them, when that is
    /// why the run stops (see [`ReplicaRun::request_stop`]).
    pub outgrew: Option<u32>,
    pub aborted: Option<String>,
    pub evidence: Option<Evidence>,
    pub traffic: Traffic,
    /// What happened in the run, for the monitor's page.
    pub events: Events,
    /// Signals this replica's ticks sent to other shards, and took from them.
    pub signals_out: u64,
    pub signals_in: u64,
    /// Edits the ticks this replica computed asked for of synapses that don't exist.
    pub dropped_edits: u64,
    /// Results taken from other replicas in place of computing them.
    pub taken: u64,
    /// The bytes of those results, and how many of them came over the link: of a result this
    /// replica holds most of, only the blocks that differ come.
    pub taken_whole: u64,
    pub taken_bytes: u64,
    /// Ticks the others had completed that this replica computed itself, from the log.
    pub replayed: u64,
    /// The manifest this replica was given for the run to go on with: its hash and the tick
    /// it holds from.
    pub next: Option<(String, u64)>,
    /// When the history was last kept for after the run (`Shared::keep_history`).
    pub kept_at: Option<Instant>,
    /// Replicas a question was to be passed on to that didn't answer, and since when.
    pub unreachable: HashMap<String, Instant>,
    /// Replicas no question could be passed on to, directly or through others, and since when.
    pub no_way: HashMap<String, Instant>,
    /// Questions this replica passed on for others, and questions of its own that others
    /// passed on.
    pub relayed: u64,
    pub through_relays: u64,
    /// Of the questions passed on, those that went to a replica that passed them on in turn.
    pub relayed_further: u64,
}
