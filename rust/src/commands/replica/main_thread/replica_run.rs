//! `ReplicaRun`: everything the main thread holds for the run.

use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use crate::commands::replica::client::Client;
use crate::commands::replica::main_thread::balance::Balance;
use crate::commands::replica::shared::Shared;
use crate::domain::edge_changes::EdgeChanges;
use crate::domain::edge_target::EdgeTargets;
use crate::domain::format::Status;
use crate::domain::plan::Plan;
use crate::engine::barrier;
use crate::engine::chunk_processor::ChunkProcessor;
use crate::engine::graph_file::GraphFile;
use crate::engine::inputs::Inputs;
use crate::engine::recorder::Recorder;
use crate::platform::error;
use crate::platform::hash;
use crate::platform::identity::Identity;
use crate::platform::interrupt::Interrupt;

/// The run of one replica, on the main thread.
pub struct ReplicaRun<'a> {
    pub client: Client<'a>,
    pub identity: &'a Identity,
    pub interrupt: &'a Interrupt,
    pub file: GraphFile,
    pub plan: Plan,
    pub processor: ChunkProcessor<'a>,
    /// The shard's lists (`edgeTarget`), as the last barrier left them, in every tier; the
    /// GPU holds the view of a chunk's (`barrier::upload_lists`, `ChunkProcessor::tick_chunk`).
    pub targets: EdgeTargets,
    /// The most bytes `targets` may take in the run (`planning::section_cap`).
    pub section_cap: u64,
    /// The hash of the digest words of `targets` (`digest::target_words`), once computed: what a
    /// vote says of the lists, until they change.
    pub targets_hash: Option<hash::Hash>,
    /// Whether the lists grew past the room this run planned for them (`barrier::Moved::outgrown`),
    /// at a barrier or with a result taken, and why: the GPU wasn't given them, so every replica
    /// stops (see [`Stop::Outgrown`]) and the next run plans for them. The ticks up to the stop
    /// read them from a view buffer grown for them (`barrier::fit_lists`).
    pub outgrown: Option<barrier::Outgrown>,
    /// The tick this replica found its lists outgrown at, before the last tick of the run: the
    /// one it stopped the run for.
    pub outgrown_at: Option<u64>,
    pub nodes: Vec<u8>,
    /// The edge records, as the last tick left them: every tick copies back those it changed,
    /// also when the shard is one chunk that stays on the GPU.
    pub edges: Vec<u8>,
    /// The edge records changed since the file was last written: of the whole shard when it
    /// is held in RAM, of the chunk being run in the `file` tier.
    pub changes: EdgeChanges,
    /// The `file` tier: the records are in the file and nowhere else (`nodes` and `edges` are
    /// empty), a tick reads and writes them a chunk at a time, and the file is "being written"
    /// from the first tick until a write at a barrier made it whole. A result the others ask
    /// for is copied to a file of its own (`keep_in_file`).
    pub in_file: bool,
    /// Whether the file's status is "complete".
    pub file_whole: bool,
    /// The whole shard is one chunk that stays on the GPU.
    pub resident: bool,
    pub ranges: Vec<Range<u64>>,
    /// One queue per other replica, emptied by a thread of its own: a replica that can't be
    /// reached delays nobody else's votes.
    pub senders: Vec<(String, Sender<Arc<Vec<u8>>>)>,
    /// Where a queue for a replica that a new manifest adds goes, to get its thread.
    pub pushers: Sender<(String, Receiver<Arc<Vec<u8>>>)>,
    /// The manifest the replica was started with: a file `<that>.next` beside it is the
    /// manifest the run goes on with (`look_for_next_manifest`).
    pub manifest_path: PathBuf,
    /// The hash of a next manifest this replica can't follow, so that it says so once.
    pub refused: Option<hash::Hash>,
    /// The tick whose result is on the GPU and in `nodes`, not yet mixed with what other
    /// shards sent.
    pub result: Option<u64>,
    pub stop_requested: bool,
    /// How long the replica waits before a tick it computes in step with the run (`--delay`,
    /// or the network file's `delay`).
    pub pace: Duration,
    /// Test-only: a wait before every tick it computes, as on a slow machine.
    pub delay: Option<Duration>,
    pub lie_from: Option<u64>,
    pub fault_at: Option<u64>,
    pub target_fault_at: Option<u64>,
    /// Which computation of the tick the result in place is of (see `vote::Tally`), and the
    /// tick this replica last voted for.
    pub attempt: u32,
    pub voted: Option<u64>,
    /// The digest of the result this replica last computed.
    pub own_digest: Option<hash::Hash>,
    /// The edits that named an edge that doesn't exist in the result in place, if this
    /// replica computed it: counted at the barrier.
    pub dropped_edits: u64,
    /// The tick count the replicas of the run had reached when this one started.
    pub frontier: u64,
    pub rejoining: bool,
    /// Whether the tick under way is one the others completed, computed here from the log.
    pub replaying: bool,
    /// The records before the running tick, in a run that computes a tick again when no
    /// quorum agrees on it.
    pub before: Option<Before>,
    /// The digest words of the result in place (see `result`), while this replica holds it
    /// whole: its own of a tick it computed to the end, or one it took.
    pub words: Option<Vec<u32>>,
    /// The tick count the file holds.
    pub written: u64,
    pub low_disk: bool,
    /// The outputs of the nodes in tick `outputs_of`, for the monitor. A shard that is one
    /// chunk leaves them on the GPU until they are asked for.
    pub outputs: Vec<u8>,
    /// The tick this replica last computed with its outputs kept.
    pub outputs_of: Option<u64>,
    pub feeds: Feeds,
    /// The ticks measured, and what was told of the run's balance.
    pub balance: Balance,
}

/// Why a replica stops every replica of the run ([`ReplicaRun::request_stop`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stop {
    /// A Ctrl-C here.
    CtrlC,
    /// Its lists grew past the room its run planned for them (see `ReplicaRun::outgrown`): no
    /// run of this one's may read them, so every replica stops at one tick and writes its file
    /// there, and a next run plans for the lists as they are (`barrier::outgrown`).
    Outgrown,
}

/// The records of a shard before a tick.
#[derive(Default)]
pub struct Before {
    pub(super) nodes: Vec<u8>,
    pub(super) edges: Vec<u8>,
}

/// What a replica takes from outside and writes besides its file: `--input`, `--record` and
/// `--record-outputs`.
#[derive(Default)]
pub struct Feeds {
    pub inputs: Option<Inputs>,
    /// The recording of the shard's node records after every tick.
    pub nodes: Option<Recorder>,
    /// The recording of the outputs of every tick.
    pub outputs: Option<Recorder>,
    /// The tick whose frame was written last.
    pub recorded: Option<u64>,
}

impl ReplicaRun<'_> {
    pub fn shared(&self) -> &Shared {
        self.client.shared
    }

    /// The `file` tier: marks the file "being written" before the first change since it was
    /// last whole, and synced, as every overwrite.
    pub(super) fn mark_writing(&mut self) -> error::Result<()> {
        if self.in_file && self.file_whole {
            let file = &mut self.file;
            let path = file.path().to_path_buf();
            self.interrupt
                .start_overwrite_of(&path, || file.set_status(Status::Writing))?;
            self.file_whole = false;
        }
        Ok(())
    }

    pub fn path(&self) -> String {
        self.file.path().display().to_string()
    }

    pub(super) fn set_phase(&self, phase: &'static str) {
        self.shared().state().phase = phase;
    }
}
