//! One replica of a shard in a run of several processes: `spikke PATH --manifest FILE
//! --identity KEY`, and `spikke sync`.
//!
//! Every replica of a shard computes every tick on the same state. One that finished signs a
//! vote for the digest of its result (`vote.rs`); a tick of a shard is committed when as many
//! replicas as its quorum voted the same. At the barrier a replica takes, for each other shard,
//! the batch of signals that shard's committed result names, checks it against the vote, and
//! only then ends the tick. A replica that finds a tick of its shard committed before it
//! computed it, or that voted something else, doesn't compute: it takes the result from a
//! replica that has it and checks it against the committed digest.
//!
//! Replicas talk only over the link (`link.rs`): one question and one answer per connection,
//! from and to the keys of the manifest. Nothing here trusts an answer: votes are signed, and
//! batches and results are compared with what the committed votes say.

use std::collections::{BTreeMap, HashMap};
use std::env;
use std::error::Error;
use std::fs::{self, File};
use std::io;
use std::iter;
use std::net::{TcpListener, TcpStream};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, RwLock};
use std::thread::{self, Scope};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::chunk_processor::{ChunkProcessor, Incoming, OUTPUT_BYTES, Sent};
use crate::cli::Options;
use crate::digest;
use crate::events::{self, Events};
use crate::format::{INBOX_VALUE_BYTES, NODE_BYTES, Shape, Shard, Status};
use crate::gpu::{self, Gpu};
use crate::graph_file::{GraphFile, Section};
use crate::identity::Identity;
use crate::inputs::Inputs;
use crate::interrupt::Interrupt;
use crate::link::{Answer, Link, Question};
use crate::live::{self, Listener, Reply};
use crate::manifest::{Manifest, Replica};
use crate::monitor;
use crate::plan::{self, Budgets, Plan, Tier};
use crate::progress;
use crate::recorder::Recorder;
use crate::run::{self, ChunkBytes, IO_SLICE_BYTES, Outcome, Transfer};
use crate::system;
use crate::traffic::{self, Kind, PeerRow, Traffic};
use crate::vote::{BATCH_RECORD_BYTES, Batch, Components, Evidence, Rule, Tally, Vote};

/// Test-only hook: wait this many milliseconds before computing each tick, as a slow machine
/// would.
const DELAY_MS: &str = "SPIKKE_TEST_REPLICA_DELAY_MS";

/// Test-only hook: vote for a result this replica didn't compute, from this tick on.
const LIE_FROM_TICK: &str = "SPIKKE_TEST_REPLICA_LIE_FROM_TICK";

/// Test-only hook: a fault in this tick: one bit of the last node record this replica computed
/// is wrong, once.
const FAULT_AT_TICK: &str = "SPIKKE_TEST_REPLICA_FAULT_AT_TICK";

/// Test-only hook: the names of replicas, separated by commas, that this replica can't reach
/// directly, as if the network between them dropped everything.
const UNREACHABLE: &str = "SPIKKE_TEST_REPLICA_UNREACHABLE";

/// What a question for another replica starts with when a third one is asked to pass it on:
/// then the name of the replica it is for, then the question.
const RELAY: &str = "/replica/relay/";

/// The most replicas that pass one question on, one after the other: the replica that asks,
/// three in between, and the one the question is for. A bound on what one question can cost;
/// a way that needs more hops than this is not looked for.
const MAX_RELAYS: usize = 3;

/// Test-only hook: give up waiting for the other replicas after this many milliseconds, not
/// after [`GIVE_UP_AFTER`].
const GIVE_UP_MS: &str = "SPIKKE_TEST_GIVE_UP_MS";

/// Test-only hook: wait this many milliseconds for the replicas that aren't up yet before a
/// run starts without them, not [`START_GRACE`].
const START_GRACE_MS: &str = "SPIKKE_TEST_START_GRACE_MS";

/// The most bytes asked for in one question: well under what the link carries in an answer.
const PIECE_BYTES: usize = 1 << 20;

/// Ticks whose votes and batches a replica keeps after it completed them, for replicas that
/// are behind.
const KEEP_TICKS: u64 = 4;

/// How long a wait sleeps before it looks again.
const WAIT: Duration = Duration::from_millis(20);
/// How often a replica that waits asks for votes that weren't pushed to it.
const PULL_EVERY: Duration = Duration::from_millis(250);
/// How often a replica writes down its traffic history and events for after the run.
const KEEP_HISTORY_EVERY: Duration = Duration::from_secs(30);
/// How long a replica that didn't answer is left alone.
const DOWN_FOR: Duration = Duration::from_secs(1);
/// How often a replica that waits says what for.
const REPORT_EVERY: Duration = Duration::from_secs(10);
/// How long a replica waits for what it needs for a tick before it checks whether its shard
/// went on without it.
const STALE_AFTER: Duration = Duration::from_millis(500);
/// How long a replica that was asked to hold waits for the tick to stop at.
const HOLD_FOR: Duration = Duration::from_secs(20);
/// How long a replica that must stop, or take a result from another, goes without progress
/// before it gives up.
const GIVE_UP_AFTER: Duration = Duration::from_secs(30);
/// How long a finished replica stays to serve the ones that aren't done.
const LINGER_FOR: Duration = Duration::from_secs(3);
/// How long a run that has its quorums waits for the replicas that aren't up yet, so that
/// replicas started together also run together.
const START_GRACE: Duration = Duration::from_secs(10);
/// The most connections served at once.
const MAX_CONNECTIONS: usize = 64;
/// For how long after the monitor's last request for records the replica keeps a view for it.
const VIEW_WANTED_FOR: Duration = Duration::from_secs(3);
/// The least time between two views: a replica with fast ticks doesn't copy every one.
const VIEW_EVERY: Duration = Duration::from_millis(500);
/// How long a request of the monitor waits for a view before it takes an older one.
const VIEW_WAIT: Duration = Duration::from_secs(2);

const JSON: &str = "application/json";
const BYTES: &str = "application/octet-stream";

/// How a process takes part in a run of replicas (`--manifest`, `--identity`, `--listen`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplicaOptions {
    /// The run's manifest.
    pub manifest: PathBuf,
    /// This replica's key pair.
    pub identity: PathBuf,
    /// `host:port` to listen on, when it isn't the address the manifest gives this replica.
    pub listen: Option<String>,
}

/// The result of a tick as another replica can take it: the node records after the tick and
/// what the shard's own edges sent in it; for a model that learns, the edge records too.
struct Snapshot {
    tick: u64,
    nodes: Vec<u8>,
    inboxes: Vec<u8>,
    edges: Option<Vec<u8>>,
    /// The digest words of the result (`ChunkProcessor::seal`): who holds a state of its own
    /// compares them with its own, block by block, and takes only the blocks that differ.
    words: Vec<u32>,
    /// A replica in the `file` tier has no room for a copy of its records in RAM: `nodes` and
    /// `edges` are empty, and the copy is this file, which has no name any more and goes when
    /// the snapshot does. The node section, then the edge section if the model learns.
    kept: Option<File>,
}

/// The shard between two ticks, for the monitor: the node records and the inboxes as a file
/// written then would hold them.
struct View {
    tick: u64,
    nodes: Vec<u8>,
    inboxes: Vec<u8>,
    /// The outputs of the nodes in the tick before `tick`, a u32 each, if this replica
    /// computed that tick: a result taken from another replica comes without them.
    outputs: Option<Vec<u8>>,
    /// The edge records, for a model that learns: other models' edges never change.
    edges: Option<Vec<u8>>,
}

/// What the monitor's page is told about the replica besides what changes.
struct About {
    tier: String,
    adapter: String,
}

/// What the main thread and the threads that answer the other replicas share.
#[derive(Default)]
struct State {
    tally: Tally,
    /// Batches by tick, sending shard and receiving shard: this replica's own, and those it
    /// took, which it can pass on.
    batches: BTreeMap<(u64, u32, u32), Arc<Vec<u8>>>,
    /// Ticks the network has been through, as far as this replica is.
    completed: u64,
    /// Whether the tick after `completed` is under way here.
    in_tick: bool,
    /// The tick count the run ends at, once the replicas agreed on a start.
    end: Option<u64>,
    phase: &'static str,
    snapshot: Option<Arc<Snapshot>>,
    snapshot_wanted: bool,
    view: Option<Arc<View>>,
    /// When the main thread last found `view` to be the state it is at.
    view_checked: Option<Instant>,
    /// When the monitor last asked for records.
    view_wanted: Option<Instant>,
    /// Since when this replica is asked not to start another tick.
    hold: Option<Instant>,
    /// The tick count every replica stops at, after a Ctrl-C on one of them.
    stop_at: Option<u64>,
    aborted: Option<String>,
    evidence: Option<Evidence>,
    traffic: Traffic,
    /// What happened in the run, for the monitor's page.
    events: Events,
    /// Signals this replica's ticks sent to other shards, and took from them.
    signals_out: u64,
    signals_in: u64,
    /// Results taken from other replicas in place of computing them.
    taken: u64,
    /// The bytes of those results, and how many of them came over the link: of a result this
    /// replica holds most of, only the blocks that differ come.
    taken_whole: u64,
    taken_bytes: u64,
    /// Ticks the others had completed that this replica computed itself, from the log.
    replayed: u64,
    /// The manifest this replica was given for the run to go on with: its hash and the tick
    /// it holds from.
    next: Option<(String, u64)>,
    /// When the history was last kept for after the run (`Shared::keep_history`).
    kept_at: Option<Instant>,
    /// Replicas a question was to be passed on to that didn't answer, and since when.
    unreachable: HashMap<String, Instant>,
    /// Replicas no question could be passed on to, directly or through others, and since when.
    no_way: HashMap<String, Instant>,
    /// Questions this replica passed on for others, and questions of its own that others
    /// passed on.
    relayed: u64,
    through_relays: u64,
    /// Of the questions passed on, those that went to a replica that passed them on in turn.
    relayed_further: u64,
}

/// Who takes part in a run: its manifest, and the link that accepts exactly its replicas.
struct Members {
    manifest: Arc<Manifest>,
    hash: String,
    link: Link,
    /// The manifest the run went by before tick `manifest.from`, if this replica knows it:
    /// the ticks before are judged by it.
    previous: Option<Arc<Manifest>>,
}

impl Members {
    fn new(manifest: Manifest, link: Link, previous: Option<Arc<Manifest>>) -> Members {
        Members {
            hash: digest::hex(&manifest.hash()),
            manifest: Arc::new(manifest),
            link,
            previous,
        }
    }

    /// The manifest that holds for tick `tick`.
    fn manifest_at(&self, tick: u64) -> &Manifest {
        match &self.previous {
            Some(previous) if tick < self.manifest.from => previous,
            _ => &self.manifest,
        }
    }
}

/// What every thread of a replica knows.
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    /// Who takes part in the run, and the link to them. Both are replaced together when the
    /// run goes on with another manifest (`ReplicaRun::change_manifest`).
    members: RwLock<Arc<Members>>,
    own: Replica,
    shape: Shape,
    /// The hash of the signals this replica reads from outside (`--input`), if any: every
    /// replica of a run must read the same.
    inputs: Option<String>,
    /// Whether the model learns: the edges are part of a result.
    learns: bool,
    /// Replicas this one can't reach directly (the `UNREACHABLE` test hook).
    cut: Vec<String>,
}

impl Shared {
    fn new(
        manifest: Manifest,
        previous: Option<Manifest>,
        link: Link,
        own: Replica,
        shape: Shape,
        completed: u64,
    ) -> Shared {
        let previous = previous.map(Arc::new);
        Shared {
            state: Mutex::new(State {
                completed,
                phase: "starting",
                ..State::default()
            }),
            changed: Condvar::new(),
            members: RwLock::new(Arc::new(Members::new(manifest, link, previous))),
            own,
            shape,
            inputs: None,
            learns: false,
            cut: env::var(UNREACHABLE)
                .map(|names| names.split(',').map(str::to_string).collect())
                .unwrap_or_default(),
        }
    }

    /// Asks `peer` over a connection to it (`body` makes it a `POST`).
    fn direct(&self, peer: &str, url: &str, body: Option<&[u8]>) -> Result<Answer, String> {
        if self.cut.iter().any(|name| name == peer) {
            return Err(format!("{peer} can't be reached from here (test hook)"));
        }
        let members = self.members();
        match body {
            Some(body) => members.link.send(peer, url, body),
            None => members.link.ask(peer, url),
        }
    }

    /// Passes a question of the replica `sender` on to the replica `rest` names
    /// (`NAME/replica/…`, or `NAME/via/A,B/replica/…` when it already went through others: the
    /// replica that asked first, then those that passed it on) and gives back its answer as it
    /// came. If `NAME` doesn't answer here, the question is passed on to a replica it hasn't
    /// been through, until [`MAX_RELAYS`] replicas have passed it on. What comes back is no more
    /// believed by the asker than any answer: votes are signed, and batches and results are
    /// compared with the committed votes. 502 if nothing from here reaches `NAME`.
    fn relay(&self, sender: &str, rest: &str, body: Option<&[u8]>) -> Answer {
        const FORM: &str = "a relayed question is /replica/relay/NAME[/via/A,B]/replica/…";
        let Some((to, inner)) = rest.split_once('/') else {
            return error_answer(400, FORM);
        };
        // Where the question has been: who asked it first, then every replica that passed it
        // on. What the sender says counts for no more than avoiding a loop: the count below
        // bounds the way of a question whatever it says.
        let (mut path, inner): (Vec<&str>, String) = match inner.strip_prefix("via/") {
            Some(rest) => {
                let Some((names, inner)) = rest.split_once('/') else {
                    return error_answer(400, FORM);
                };
                (names.split(',').collect(), format!("/{inner}"))
            }
            None => (Vec::new(), format!("/{inner}")),
        };
        if !inner.starts_with("/replica/") || inner.starts_with(RELAY) {
            return error_answer(400, "only a question of a replica is passed on");
        }
        let manifest = self.manifest();
        let known = |name: &str| manifest.replica_named(name).is_some();
        if to == self.own.name || !known(to) || !path.iter().all(|name| known(name)) {
            return error_answer(404, "no such replica to pass the question on to");
        }
        if !path.contains(&sender) {
            path.push(sender);
        }
        if path.len() > MAX_RELAYS {
            return error_answer(400, "the question was passed on too many times");
        }
        let sent = body.map_or(0, <[u8]>::len);
        let fresh = |since: &Instant| since.elapsed() < DOWN_FOR;
        // A replica that didn't answer a moment ago is not tried for every question, and
        // neither are the others once none of them reached it.
        let (lost, no_way) = {
            let state = self.state();
            (
                state.unreachable.get(to).is_some_and(fresh),
                state.no_way.get(to).is_some_and(fresh),
            )
        };
        if no_way {
            return error_answer(502, "nothing from here reaches the replica either");
        }
        if !lost {
            if let Ok(answer) = self.direct(to, &inner, body) {
                let mut state = self.state();
                state.unreachable.remove(to);
                state.relayed += 1;
                state.traffic.sent(to, Kind::Relay, sent);
                state.traffic.received(to, Kind::Relay, answer.body.len());
                return answer;
            }
            self.state()
                .unreachable
                .insert(to.to_string(), Instant::now());
        }
        // Not from here: through a replica the question hasn't been to, if it may go further.
        if path.len() < MAX_RELAYS {
            let own = self.own.name.as_str();
            let onward = format!("{RELAY}{to}/via/{},{own}{inner}", path.join(","));
            for next in &manifest.replicas {
                let name = next.name.as_str();
                if name == own || name == to || path.contains(&name) {
                    continue;
                }
                if self.state().unreachable.get(name).is_some_and(fresh) {
                    continue;
                }
                match self.direct(name, &onward, body) {
                    // 502 is that replica's own word for "not from here either".
                    Ok(answer) if answer.status == 502 => {}
                    Ok(answer) => {
                        let mut state = self.state();
                        state.relayed += 1;
                        state.relayed_further += 1;
                        state.traffic.sent(name, Kind::Relay, sent);
                        state.traffic.received(name, Kind::Relay, answer.body.len());
                        return answer;
                    }
                    Err(_) => {
                        self.state()
                            .unreachable
                            .insert(name.to_string(), Instant::now());
                    }
                }
            }
        }
        self.state().no_way.insert(to.to_string(), Instant::now());
        error_answer(502, "nothing from here reaches the replica either")
    }

    fn members(&self) -> Arc<Members> {
        Arc::clone(&self.members.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// The manifest the run goes by now.
    fn manifest(&self) -> Arc<Manifest> {
        Arc::clone(&self.members().manifest)
    }

    /// How tick `tick` of `shard` is committed: by the manifest that holds for that tick.
    fn rule(&self, shard: u32, tick: u64) -> Rule {
        self.members().manifest_at(tick).rule(shard)
    }

    fn manifest_hash(&self) -> String {
        self.members().hash.clone()
    }

    /// Prints `text`, a warning to stderr and anything else to stdout, and keeps it as an event
    /// for the monitor's page. Takes the state's lock: never call it while holding it.
    fn tell(&self, kind: events::Kind, text: &str) {
        if kind == events::Kind::Warning {
            eprintln!("{text}");
        } else {
            println!("{text}");
        }
        self.note(kind, text);
    }

    /// Takes up the traffic history and the events the last run of the file at `path` kept,
    /// when it was a run of this network.
    fn restore_history(&self, path: &Path) {
        let Some(kept) = live::take_up(path, &self.shape) else {
            return;
        };
        if kept["network"].as_str() != Some(&format!("{:016x}", self.shape.network)) {
            return;
        }
        let mut state = self.state();
        state.traffic.restore_history(&kept["traffic"]);
        state.events.restore(&kept["events"]);
    }

    /// Keeps the traffic history and the events for the monitor to show after the run, and
    /// for the next run of the file to go on from. Best effort: the monitor is a convenience.
    fn keep_history(&self, path: &Path) {
        let kept = {
            let mut state = self.state();
            state.kept_at = Some(Instant::now());
            json!({
                "network": format!("{:016x}", self.shape.network),
                "traffic": state.traffic.history_to_keep(traffic::now_ms()),
                "events": state.events.page(0),
            })
        };
        let _ = live::keep(path, &self.shape, &kept);
    }

    /// Keeps `text` as an event for the monitor's page, without printing it. Takes the state's
    /// lock: never call it while holding it.
    fn note(&self, kind: events::Kind, text: &str) {
        let mut state = self.state();
        let tick = state.completed;
        let text = text.strip_prefix("WARNING: ").unwrap_or(text);
        state.events.add(kind, tick, text.to_string());
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // A panic while holding the lock leaves nothing half-changed that the others act on:
        // every change is a single insert or assignment.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes in the votes in `bytes`. Votes that aren't genuine, or of a replica that may not
    /// vote for the shard they name, are left out.
    fn take_votes(&self, bytes: &[u8]) {
        let Some(votes) = Vote::decode_all(bytes) else {
            return;
        };
        let members = self.members();
        let mut state = self.state();
        let oldest = state.completed.saturating_sub(members.manifest.log);
        for vote in votes {
            // Who may vote for a tick is the manifest's that holds for it.
            let manifest = members.manifest_at(vote.tick);
            let allowed = manifest
                .replica_with(&vote.replica)
                .is_some_and(|replica| replica.shard == vote.shard)
                && vote.components.batches.len() == manifest.shards() as usize
                && vote.tick >= oldest
                && vote.attempt <= manifest.retries
                && vote.is_genuine(manifest.network);
            if !allowed {
                continue;
            }
            if let Err(evidence) = state.tally.add(vote) {
                state.evidence.get_or_insert(evidence);
            }
        }
        drop(state);
        self.changed.notify_all();
    }

    fn name_of(&self, question: &Question) -> String {
        let manifest = self.manifest();
        question
            .from
            .and_then(|key| manifest.replica_with(&key))
            .map_or_else(|| "?".to_string(), |replica| replica.name.clone())
    }

    fn status(&self, state: &State) -> Value {
        json!({
            "manifest": self.manifest_hash(),
            "name": self.own.name,
            "shard": self.own.shard,
            "tick": state.completed,
            "end": state.end,
            "state": state.phase,
            "inputs": self.inputs,
            "next": state.next.as_ref().map(|(hash, _)| hash),
            "nextFrom": state.next.as_ref().map(|(_, from)| from),
        })
    }

    /// Answers one request of the monitor on this machine (`live.rs`). Nothing here changes
    /// the run: the one thing a request leaves behind is the wish for a view.
    fn live(&self, request: &str, edges: Option<&[u8]>, about: &About) -> Reply {
        let words: Vec<&str> = request.split(' ').collect();
        match words.as_slice() {
            ["status"] => {
                let state = self.state();
                let shape = self.shape;
                let status = json!({
                    "replica": self.own.name,
                    "network": format!("{:016x}", shape.network),
                    "shard": shape.shard.index(),
                    "shardCount": shape.shard.count(),
                    "firstNode": shape.first_node,
                    "nodeCount": shape.nodes,
                    "sizes": shape.dimensions.used_sizes(),
                    "edgesPerNode": shape.edges_per_node,
                    "channels": shape.channels,
                    "tier": about.tier,
                    "adapter": about.adapter,
                    "tick": state.completed,
                    "end": state.end,
                    "state": page_state(state.phase),
                });
                Reply::json(200, &status)
            }
            ["traffic"] => {
                let peers = self.manifest().peers_of(&self.own.name);
                let rows: Vec<PeerRow<'_>> = peers
                    .iter()
                    .map(|peer| PeerRow {
                        name: &peer.name,
                        address: &peer.address,
                    })
                    .collect();
                Reply::json(200, &self.state().traffic.page(&rows, traffic::now_ms()))
            }
            ["traffic", "history"] => {
                Reply::json(200, &self.state().traffic.history(traffic::now_ms()))
            }
            ["events", after] => match after.parse::<u64>() {
                Ok(after) => Reply::json(200, &self.state().events.page(after)),
                Err(_) => Reply::error(400, "after must be a whole number"),
            },
            ["bytes", "outputs", first, count] => {
                let (Ok(first), Ok(count)) = (first.parse::<u64>(), count.parse::<u64>()) else {
                    return Reply::error(400, "first and count must be whole numbers");
                };
                if count > monitor::MAX_BYTES_PER_REQUEST / OUTPUT_BYTES {
                    return Reply::error(400, "too many outputs for one request");
                }
                let first = first.min(self.shape.nodes);
                let end = first + count.min(self.shape.nodes - first);
                let range = run::to_usize_range(&(first * OUTPUT_BYTES..end * OUTPUT_BYTES));
                match self.view() {
                    Some(view) => match &view.outputs {
                        Some(outputs) => Reply::bytes(outputs[range].to_vec()),
                        None => Reply::error(
                            404,
                            "no outputs: this replica didn't compute its latest tick (none ran \
                             yet, or it took the result from another replica)",
                        ),
                    },
                    None => Reply::error(
                        409,
                        "the replica is inside a tick: its records can be read between two ticks",
                    ),
                }
            }
            ["bytes", section, first, count] => {
                let section = match *section {
                    "nodes" => Section::Nodes,
                    "edges" => Section::Edges,
                    "inboxes" => Section::Inboxes,
                    _ => return Reply::error(400, "no such section"),
                };
                let (Ok(first), Ok(count)) = (first.parse::<u64>(), count.parse::<u64>()) else {
                    return Reply::error(400, "first and count must be whole numbers");
                };
                let range = match monitor::byte_range(self.shape, section, first, count) {
                    Ok(range) => run::to_usize_range(&range),
                    Err(reason) => return Reply::error(400, &reason),
                };
                // Edges never change in a run, unless the model learns.
                if let (Section::Edges, Some(edges)) = (section, edges) {
                    return Reply::bytes(edges[range].to_vec());
                }
                match self.view() {
                    Some(view) if section == Section::Nodes => {
                        Reply::bytes(view.nodes[range].to_vec())
                    }
                    Some(view) if section == Section::Edges => match &view.edges {
                        Some(edges) => Reply::bytes(edges[range].to_vec()),
                        None => Reply::error(409, "the replica holds no copy of its edges"),
                    },
                    Some(view) => Reply::bytes(view.inboxes[range].to_vec()),
                    None => Reply::error(
                        409,
                        "the replica is inside a tick: its records can be read between two ticks",
                    ),
                }
            }
            _ => Reply::error(400, "no such request"),
        }
    }

    /// The view of the shard for the monitor: one the main thread made or confirmed after this
    /// call, or if it is busy for `VIEW_WAIT`, the last one it made.
    fn view(&self) -> Option<Arc<View>> {
        let asked = Instant::now();
        let mut state = self.state();
        loop {
            state.view_wanted = Some(Instant::now());
            let fresh = state.view_checked.is_some_and(|checked| checked >= asked);
            if fresh || asked.elapsed() > VIEW_WAIT {
                return state.view.clone();
            }
            state = self
                .changed
                .wait_timeout(state, WAIT)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Answers one question of another replica.
    fn respond(&self, question: &Question) -> Answer {
        let peer = self.name_of(question);
        let (path, query) = question
            .url
            .split_once('?')
            .unwrap_or((question.url.as_str(), ""));
        let number = |name: &str| -> Option<u64> {
            query
                .split('&')
                .filter_map(|pair| pair.split_once('='))
                .find(|(key, _)| *key == name)
                .and_then(|(_, value)| value.parse().ok())
        };
        let (kind, answer) = match (path, &question.body) {
            _ if question.url.starts_with(RELAY) => (
                Kind::Relay,
                self.relay(
                    &peer,
                    &question.url[RELAY.len()..],
                    question.body.as_deref(),
                ),
            ),
            ("/replica/status", None) => {
                (Kind::Status, json_answer(200, &self.status(&self.state())))
            }
            ("/replica/vote", Some(body)) => {
                self.take_votes(body);
                (Kind::Vote, json_answer(200, &json!({ "ok": true })))
            }
            ("/replica/votes", None) => (Kind::Vote, self.votes(number("shard"), number("tick"))),
            ("/replica/batch", None) => (
                Kind::Batch,
                self.batch(
                    number("tick"),
                    number("from"),
                    number("to"),
                    number("offset"),
                    number("length"),
                ),
            ),
            ("/replica/snapshot", None) => {
                let mut state = self.state();
                state.snapshot_wanted = true;
                let tick = state.snapshot.as_ref().map(|snapshot| snapshot.tick);
                (Kind::State, json_answer(200, &json!({ "tick": tick })))
            }
            ("/replica/words", None) => (
                Kind::State,
                self.piece_of_words(number("tick"), number("offset"), number("length")),
            ),
            ("/replica/state", None) => (
                Kind::State,
                self.piece_of_state(query, number("tick"), number("offset"), number("length")),
            ),
            ("/replica/hold", Some(_)) => {
                let mut state = self.state();
                state.hold = Some(Instant::now());
                let tick = state.completed + u64::from(state.in_tick);
                (Kind::Control, json_answer(200, &json!({ "tick": tick })))
            }
            ("/replica/stop", Some(_)) => match number("tick") {
                Some(tick) => {
                    let mut state = self.state();
                    state.stop_at = Some(tick);
                    state.hold = None;
                    (Kind::Control, json_answer(200, &json!({ "ok": true })))
                }
                None => (Kind::Control, error_answer(400, "stop takes a tick")),
            },
            ("/replica/abort", Some(body)) => {
                let reason = String::from_utf8_lossy(body).into_owned();
                self.state()
                    .aborted
                    .get_or_insert(format!("replica {peer} stopped the run: {reason}"));
                (Kind::Control, json_answer(200, &json!({ "ok": true })))
            }
            _ => (Kind::Control, error_answer(404, "no such request")),
        };
        let mut state = self.state();
        let asked = question.body.as_ref().map_or(0, Vec::len);
        state.traffic.received(&peer, kind, asked);
        state.traffic.sent(&peer, kind, answer.body.len());
        drop(state);
        self.changed.notify_all();
        answer
    }

    fn votes(&self, shard: Option<u64>, tick: Option<u64>) -> Answer {
        let (Some(shard), Some(tick)) = (shard, tick) else {
            return error_answer(400, "votes takes a shard and a tick");
        };
        let state = self.state();
        let mut body: Vec<u8> = Vec::new();
        for vote in state.tally.votes(shard as u32, tick) {
            body.extend(vote.encode());
        }
        Answer {
            status: 200,
            content_type: BYTES.to_string(),
            body,
        }
    }

    fn batch(
        &self,
        tick: Option<u64>,
        from: Option<u64>,
        to: Option<u64>,
        offset: Option<u64>,
        length: Option<u64>,
    ) -> Answer {
        let (Some(tick), Some(from), Some(to), Some(offset), Some(length)) =
            (tick, from, to, offset, length)
        else {
            return error_answer(400, "batch takes tick, from, to, offset and length");
        };
        let held = self
            .state()
            .batches
            .get(&(tick, from as u32, to as u32))
            .cloned();
        match held {
            Some(batch) => piece(&batch, offset, length),
            None => error_answer(404, "that batch isn't held here"),
        }
    }

    fn piece_of_words(
        &self,
        tick: Option<u64>,
        offset: Option<u64>,
        length: Option<u64>,
    ) -> Answer {
        let (Some(tick), Some(offset), Some(length)) = (tick, offset, length) else {
            return error_answer(400, "words takes tick, offset and length");
        };
        let snapshot = self.state().snapshot.clone();
        match snapshot.filter(|snapshot| snapshot.tick == tick) {
            Some(snapshot) => piece(bytemuck::cast_slice(&snapshot.words), offset, length),
            None => error_answer(409, "the result of that tick isn't held here"),
        }
    }

    fn piece_of_state(
        &self,
        query: &str,
        tick: Option<u64>,
        offset: Option<u64>,
        length: Option<u64>,
    ) -> Answer {
        let (Some(tick), Some(offset), Some(length)) = (tick, offset, length) else {
            return error_answer(400, "state takes tick, section, offset and length");
        };
        let snapshot = self.state().snapshot.clone();
        let Some(snapshot) = snapshot.filter(|snapshot| snapshot.tick == tick) else {
            return error_answer(409, "the result of that tick isn't held here");
        };
        let wants = |section: &str| query.split('&').any(|pair| pair == section);
        if wants("section=inboxes") {
            piece(&snapshot.inboxes, offset, length)
        } else if let (Some(kept), true) = (
            &snapshot.kept,
            wants("section=nodes") || wants("section=edges"),
        ) {
            if wants("section=edges") && !self.learns {
                return error_answer(404, "no tick of this run changes edges");
            }
            let nodes = self.shape.node_section_bytes();
            let (start, size) = if wants("section=nodes") {
                (0, nodes)
            } else {
                (nodes, self.shape.edge_section_bytes())
            };
            piece_of_file(kept, start, size, offset, length)
        } else if wants("section=nodes") {
            piece(&snapshot.nodes, offset, length)
        } else if wants("section=edges") {
            match &snapshot.edges {
                Some(edges) => piece(edges, offset, length),
                None => error_answer(404, "no tick of this run changes edges"),
            }
        } else {
            error_answer(400, "a section is nodes, inboxes or edges")
        }
    }
}

/// A piece of the `size` bytes that start at `start` of `file`, as [`piece`] cuts one.
fn piece_of_file(file: &File, start: u64, size: u64, offset: u64, length: u64) -> Answer {
    use std::os::unix::fs::FileExt;
    let first = offset.min(size);
    let end = first
        .saturating_add(length.min(PIECE_BYTES as u64))
        .min(size);
    let mut body = vec![0u8; run::to_usize(end - first)];
    match file.read_exact_at(&mut body, start + first) {
        Ok(()) => Answer {
            status: 200,
            content_type: BYTES.to_string(),
            body,
        },
        Err(err) => error_answer(500, &format!("reading a kept result: {err}")),
    }
}

/// A replica's phase as the monitor's page names states.
fn page_state(phase: &str) -> &'static str {
    match phase {
        "computing" => "computing",
        "waiting for a quorum" => "waiting_for_quorum",
        "at the barrier" => "at_barrier",
        "catching up" => "catching_up",
        "holding" => "holding",
        "writing its file" => "writing",
        "finished" => "finished",
        _ => "starting",
    }
}

fn json_answer(status: u16, value: &Value) -> Answer {
    Answer {
        status,
        content_type: JSON.to_string(),
        body: value.to_string().into_bytes(),
    }
}

fn error_answer(status: u16, message: &str) -> Answer {
    json_answer(status, &json!({ "error": message }))
}

/// Bytes `offset..offset + length` of `bytes`, at most [`PIECE_BYTES`] and what there is.
fn piece(bytes: &[u8], offset: u64, length: u64) -> Answer {
    let start = (offset as usize).min(bytes.len());
    let end = start
        .saturating_add((length as usize).min(PIECE_BYTES))
        .min(bytes.len());
    Answer {
        status: 200,
        content_type: BYTES.to_string(),
        body: bytes[start..end].to_vec(),
    }
}

/// The node ranges of every shard of a network of `shape`'s space, in shard order.
fn shard_ranges(shape: Shape) -> Vec<Range<u64>> {
    let total = shape.dimensions.node_count();
    let count = shape.shard.count();
    (0..count)
        .map(|index| {
            Shard::try_new(index, count)
                .expect("index is below count")
                .nodes(total)
        })
        .collect()
}

/// What a tick sent to each shard, as the bytes of one batch per shard: a record per node and
/// channel that was sent anything (the node's index in its file, the channel, the sum), in the
/// order of node and then channel. The same signals give the same bytes in whatever order the
/// GPU sent them.
fn batches_of(sent: &[Sent], ranges: &[Range<u64>]) -> gpu::Result<Vec<Vec<u8>>> {
    let mut sums: Vec<BTreeMap<(u32, u32), i32>> = vec![BTreeMap::new(); ranges.len()];
    for signal in sent {
        let shard = ranges.partition_point(|range| range.start <= signal.to) - 1;
        if signal.to >= ranges[shard].end {
            return Err(format!("a signal to node {} belongs to no shard", signal.to).into());
        }
        let node = (signal.to - ranges[shard].start) as u32;
        let sum = sums[shard].entry((node, signal.channel)).or_insert(0);
        *sum = sum.wrapping_add(signal.amount);
    }
    Ok(sums
        .into_iter()
        .map(|sums| {
            let mut bytes: Vec<u8> = Vec::with_capacity(sums.len() * BATCH_RECORD_BYTES);
            for ((node, channel), amount) in sums {
                bytes.extend_from_slice(&node.to_le_bytes());
                bytes.extend_from_slice(&channel.to_le_bytes());
                bytes.extend_from_slice(&amount.to_le_bytes());
            }
            bytes
        })
        .collect())
}

/// The records of a batch, for the GPU. `None` if the bytes aren't whole records.
fn records_of(batch: &[u8]) -> Option<Vec<Incoming>> {
    if !batch.len().is_multiple_of(BATCH_RECORD_BYTES) {
        return None;
    }
    Some(
        batch
            .chunks_exact(BATCH_RECORD_BYTES)
            .map(|record| {
                let word =
                    |at: usize| u32::from_le_bytes(record[at..at + 4].try_into().expect("4 bytes"));
                Incoming {
                    node: word(0),
                    channel: word(4),
                    amount: word(8) as i32,
                }
            })
            .collect(),
    )
}

/// Adds the records of `batch` to `inboxes`, the inbox section of a file with `channels` values
/// per node: what `deliver` does on the GPU.
fn add_to_inboxes(inboxes: &mut [u8], channels: u32, batch: &[u8]) {
    for record in records_of(batch).unwrap_or_default() {
        if record.channel >= channels {
            continue;
        }
        let at = (record.node as usize * channels as usize + record.channel as usize) * 4;
        if let Some(value) = inboxes.get_mut(at..at + 4) {
            let sum = i32::from_le_bytes((&*value).try_into().expect("4 bytes"))
                .wrapping_add(record.amount);
            value.copy_from_slice(&sum.to_le_bytes());
        }
    }
}

/// The hash of one family of a result's digest words (node, inbox or edge blocks).
fn words_hash(words: &[u32]) -> digest::Hash {
    digest::sha256(&[bytemuck::cast_slice(words)])
}

/// The hash a vote holds for the edges of a model that doesn't learn: of blocks nothing was
/// added to.
fn unchanged_edges_hash(shape: Shape) -> digest::Hash {
    let words = digest::block_count(shape.nodes) as usize * digest::BLOCK_WORDS;
    words_hash(&vec![0u32; words])
}

/// The digest words of a result made of `nodes`, `inboxes` and, if the ticks of the run change
/// them, `edges`, when they are those the committed `vote` names. `None` when they aren't.
fn verified_words(
    shape: Shape,
    vote: &Vote,
    nodes: &[u8],
    inboxes: &[u8],
    edges: Option<&[u8]>,
) -> Option<Vec<u32>> {
    let mut words = digest::node_words(nodes);
    let family = words.len();
    let voted = &vote.components;
    if words_hash(&words) != voted.nodes {
        return None;
    }
    words.extend(digest::inbox_words(inboxes, shape.channels));
    if words_hash(&words[family..]) != voted.inboxes {
        return None;
    }
    match edges {
        Some(edges) => words.extend(digest::edge_words(
            edges,
            shape.edges_per_node as u32,
            shape.edge_bytes(),
        )),
        None => words.resize(3 * family, 0),
    }
    (words.len() == 3 * family && words_hash(&words[2 * family..]) == voted.edges).then_some(words)
}

/// The digest words of the records in `file` and of `inboxes`, as [`ChunkProcessor::seal`]
/// gives them: the edge blocks only when the model learns, zeros otherwise. Reads the node
/// section, and the edge section of a model that learns, a slice at a time.
fn words_in_file(
    file: &GraphFile,
    shape: Shape,
    learns: bool,
    inboxes: &[u8],
) -> gpu::Result<Vec<u32>> {
    let family = digest::block_count(shape.nodes) as usize * digest::BLOCK_WORDS;
    let mut words = vec![0u32; digest::FAMILIES * family];
    let per_edge_node = shape.edges_per_node * shape.edge_bytes();
    let sections = [
        (0, Section::Nodes, NODE_BYTES),
        (2, Section::Edges, if learns { per_edge_node } else { 0 }),
    ];
    for (index, section, per_node) in sections {
        if per_node == 0 {
            continue;
        }
        let slice_nodes = (IO_SLICE_BYTES as u64 / per_node).max(1);
        let mut buf: Vec<u8> = Vec::new();
        let mut first = 0u64;
        while first < shape.nodes {
            let count = slice_nodes.min(shape.nodes - first);
            buf.resize(run::to_usize(count * per_node), 0);
            file.read_at(section, first * per_node, &mut buf)?;
            let into = &mut words[index * family..(index + 1) * family];
            if section == Section::Nodes {
                digest::add_node_words(into, first as usize, &buf);
            } else {
                let edges = shape.edges_per_node as u32;
                digest::add_edge_words(into, first as usize, &buf, edges, shape.edge_bytes());
            }
            first += count;
        }
    }
    words[family..2 * family].copy_from_slice(&digest::inbox_words(inboxes, shape.channels));
    Ok(words)
}

/// The runs of consecutive blocks whose digest words differ between `own` and `theirs`, two
/// families of the same length.
fn differing_blocks(own: &[u32], theirs: &[u32]) -> Vec<Range<u64>> {
    let mut runs: Vec<Range<u64>> = Vec::new();
    let blocks = own
        .chunks_exact(digest::BLOCK_WORDS)
        .zip(theirs.chunks_exact(digest::BLOCK_WORDS));
    for (block, (own, theirs)) in (0u64..).zip(blocks) {
        if own == theirs {
            continue;
        }
        match runs.last_mut() {
            Some(run) if run.end == block => run.end = block + 1,
            _ => runs.push(block..block + 1),
        }
    }
    runs
}

/// A result a replica in the `file` tier took: the records are in its file.
struct TakenInFile {
    tick: u64,
    /// What the shard's own edges sent in the tick.
    inboxes: Vec<u8>,
    words: Vec<u32>,
}

/// A state this replica holds when it takes a result: its own result of a tick, which wasn't
/// the committed one, or was overtaken.
struct Base {
    words: Vec<u32>,
    nodes: Vec<u8>,
    inboxes: Vec<u8>,
    edges: Option<Vec<u8>>,
}

/// This replica's side of the questions: who is asked, who is left alone for a while, and what
/// came of it.
struct Client<'a> {
    shared: &'a Shared,
    /// Replicas that didn't answer, and since when.
    down: HashMap<String, Instant>,
    /// By replica that can't be reached from here: the replica that last passed a question on
    /// to it.
    via: HashMap<String, String>,
    /// Replicas no other replica reached either, and since when.
    lost: HashMap<String, Instant>,
}

impl Client<'_> {
    fn is_down(&self, peer: &str) -> bool {
        self.down
            .get(peer)
            .is_some_and(|since| since.elapsed() < DOWN_FOR)
    }

    fn count(
        &mut self,
        peer: &str,
        kind: Kind,
        sent: usize,
        answer: Result<Answer, String>,
    ) -> Option<Answer> {
        match answer {
            Ok(answer) => {
                self.down.remove(peer);
                let mut state = self.shared.state();
                state.traffic.sent(peer, kind, sent);
                state.traffic.received(peer, kind, answer.body.len());
                Some(answer)
            }
            Err(_) => {
                self.down.insert(peer.to_string(), Instant::now());
                None
            }
        }
    }

    /// Asks `peer`; `None` if it didn't answer, now or a moment ago, directly or through
    /// another replica.
    fn ask(&mut self, peer: &str, kind: Kind, url: &str) -> Option<Answer> {
        self.exchange(peer, kind, url, None)
    }

    fn send(&mut self, peer: &str, kind: Kind, url: &str, body: &[u8]) -> Option<Answer> {
        self.exchange(peer, kind, url, Some(body))
    }

    fn exchange(
        &mut self,
        peer: &str,
        kind: Kind,
        url: &str,
        body: Option<&[u8]>,
    ) -> Option<Answer> {
        if !self.is_down(peer) {
            let answer = self.shared.direct(peer, url, body);
            if let Some(answer) = self.count(peer, kind, body.map_or(0, <[u8]>::len), answer) {
                self.via.remove(peer);
                return Some(answer);
            }
        }
        self.through_relay(peer, kind, url, body)
    }

    /// Asks `peer`, which doesn't answer here, through another replica: the one that reached
    /// it last, then each of the others. `None` if none of them reaches it either; then no
    /// relay is tried again for a moment.
    fn through_relay(
        &mut self,
        peer: &str,
        kind: Kind,
        url: &str,
        body: Option<&[u8]>,
    ) -> Option<Answer> {
        if self
            .lost
            .get(peer)
            .is_some_and(|since| since.elapsed() < DOWN_FOR)
        {
            return None;
        }
        let question = format!("{RELAY}{peer}{url}");
        let mut relays: Vec<String> = self.via.get(peer).cloned().into_iter().collect();
        for other in self.peers_for(self.shared.own.shard) {
            if other != peer && !relays.contains(&other) {
                relays.push(other);
            }
        }
        for relay in relays {
            if self.is_down(&relay) {
                continue;
            }
            let answer = self.shared.direct(&relay, &question, body);
            let sent = body.map_or(0, <[u8]>::len);
            let Some(answer) = self.count(&relay, kind, sent, answer) else {
                continue;
            };
            // 502 is the relay's own word for "it doesn't answer here either".
            if answer.status == 502 {
                continue;
            }
            if self.via.insert(peer.to_string(), relay.clone()).as_ref() != Some(&relay) {
                let text =
                    format!("replica {peer} can't be reached from here: asking it through {relay}");
                self.shared.note(events::Kind::Members, &text);
            }
            self.shared.state().through_relays += 1;
            return Some(answer);
        }
        self.via.remove(peer);
        self.lost.insert(peer.to_string(), Instant::now());
        None
    }

    /// The names of every other replica: first those of `shard`, then the rest, who may pass
    /// on what they hold.
    fn peers_for(&self, shard: u32) -> Vec<String> {
        let own = &self.shared.own.name;
        let manifest = self.shared.manifest();
        let others = manifest.replicas.iter().filter(|r| r.name != *own);
        let (first, rest): (Vec<&Replica>, Vec<&Replica>) = others.partition(|r| r.shard == shard);
        first
            .into_iter()
            .chain(rest)
            .map(|replica| replica.name.clone())
            .collect()
    }

    /// Asks the replicas of `shard` for the votes they hold for its tick `tick`; with `relays`,
    /// every other replica too.
    fn pull_votes(&mut self, shard: u32, tick: u64, relays: bool) {
        let url = format!("/replica/votes?shard={shard}&tick={tick}");
        for peer in self.peers_for(shard) {
            let of_shard = self
                .shared
                .manifest()
                .replica_named(&peer)
                .is_some_and(|replica| replica.shard == shard);
            if !of_shard && !relays {
                continue;
            }
            if let Some(answer) = self.ask(&peer, Kind::Vote, &url)
                && answer.status == 200
            {
                self.shared.take_votes(&answer.body);
            }
        }
    }

    /// The committed result of tick `tick` of shard `shard`, as far as the votes held say.
    fn committed(&self, shard: u32, tick: u64) -> gpu::Result<Option<Vote>> {
        let state = self.shared.state();
        match state
            .tally
            .committed(shard, tick, self.shared.rule(shard, tick))
        {
            Ok(vote) => Ok(vote.cloned()),
            Err(evidence) => Err(evidence.describe().into()),
        }
    }

    /// Downloads `total` bytes from `peer` in pieces; `url` is the question without offset and
    /// length. `None` if the peer doesn't give all of it.
    fn download(&mut self, peer: &str, kind: Kind, url: &str, total: usize) -> Option<Vec<u8>> {
        self.download_from(peer, kind, url, 0, total)
    }

    /// [`Client::download`] of the `total` bytes from byte `start` on.
    fn download_from(
        &mut self,
        peer: &str,
        kind: Kind,
        url: &str,
        start: usize,
        total: usize,
    ) -> Option<Vec<u8>> {
        let mut bytes: Vec<u8> = Vec::with_capacity(total);
        while bytes.len() < total {
            let length = (total - bytes.len()).min(PIECE_BYTES);
            let question = format!("{url}&offset={}&length={length}", start + bytes.len());
            let answer = self.ask(peer, kind, &question)?;
            if answer.status != 200 || answer.body.len() != length {
                return None;
            }
            bytes.extend_from_slice(&answer.body);
        }
        Some(bytes)
    }

    /// Takes the batch shard `from` sent this replica's shard in tick `tick` from any replica
    /// that holds it, and checks it against the committed `vote` of that shard. `None` if
    /// nobody who answers holds it.
    fn fetch_batch(&mut self, from: u32, tick: u64, vote: &Vote) -> Option<Arc<Vec<u8>>> {
        let own = self.shared.own.shard;
        let expected = vote.components.batches[own as usize];
        if let Some(held) = self.shared.state().batches.get(&(tick, from, own)) {
            return Some(Arc::clone(held));
        }
        let total = usize::try_from(expected.count)
            .ok()?
            .checked_mul(BATCH_RECORD_BYTES)?;
        let url = format!("/replica/batch?tick={tick}&from={from}&to={own}");
        for peer in self.peers_for(from) {
            let Some(bytes) = self.download(&peer, Kind::Batch, &url, total) else {
                continue;
            };
            if Batch::of(&bytes) != expected {
                self.shared.tell(
                    events::Kind::Warning,
                    &format!(
                        "replica {peer} gave a batch of tick {tick} that isn't the committed one: \
                     left out"
                    ),
                );
                continue;
            }
            let batch = Arc::new(bytes);
            let mut state = self.shared.state();
            state.batches.insert((tick, from, own), Arc::clone(&batch));
            return Some(batch);
        }
        None
    }

    /// The replicas of this replica's group that hold the result of a committed tick, `from`
    /// or later: who, the tick, and the committed vote for it. Asking makes them keep the next
    /// result.
    fn held_results(&mut self, from: u64) -> gpu::Result<Vec<(String, u64, Vote)>> {
        let shard = self.shared.own.shard;
        let mut found: Vec<(String, u64, Vote)> = Vec::new();
        for peer in self.peers_for(shard) {
            if self.shared.manifest().replica_named(&peer).map(|r| r.shard) != Some(shard) {
                continue;
            }
            let Some(answer) = self.ask(&peer, Kind::State, "/replica/snapshot") else {
                continue;
            };
            let held: Option<u64> = serde_json::from_slice::<Value>(&answer.body)
                .ok()
                .and_then(|value| value["tick"].as_u64());
            let Some(tick) = held.filter(|&tick| tick >= from) else {
                continue;
            };
            if self.committed(shard, tick)?.is_none() {
                self.pull_votes(shard, tick, true);
            }
            if let Some(vote) = self.committed(shard, tick)? {
                found.push((peer, tick, vote));
            }
        }
        Ok(found)
    }

    /// The digest words of `peer`'s result of tick `tick`, when they are those the committed
    /// `vote` names: then they say, block by block, what the result is.
    fn fetch_words(&mut self, peer: &str, tick: u64, vote: &Vote) -> Option<Vec<u32>> {
        let family = digest::block_count(self.shared.shape.nodes) as usize * digest::BLOCK_WORDS;
        let length = digest::FAMILIES * family * size_of::<u32>();
        let url = format!("/replica/words?tick={tick}");
        let theirs = self.download(peer, Kind::State, &url, length)?;
        let theirs: Vec<u32> = bytemuck::pod_collect_to_vec(&theirs);
        let voted = &vote.components;
        let hashes = [voted.nodes, voted.inboxes, voted.edges];
        for (words, hash) in theirs.chunks_exact(family.max(1)).zip(hashes) {
            if words_hash(words) != hash {
                return None;
            }
        }
        Some(theirs)
    }

    /// [`Client::fetch_result`] for a replica in the `file` tier, whose records are in `file`
    /// and nowhere else: what comes is written to the file, and the file is then read back
    /// and compared with the digest words the committed votes name. `own` is the digest words
    /// and the next inboxes of a result the file holds whole, if it does: then only the blocks
    /// that differ come. Returns the tick, what the shard's own edges sent in it, and the
    /// digest words. The file must be marked "being written".
    fn fetch_result_in_file(
        &mut self,
        from: u64,
        file: &mut GraphFile,
        own: &mut Option<(Vec<u32>, Vec<u8>)>,
    ) -> gpu::Result<Option<TakenInFile>> {
        let shape = self.shared.shape;
        for (peer, tick, vote) in self.held_results(from)? {
            let Some(theirs) = self.fetch_words(&peer, tick, &vote) else {
                continue;
            };
            let family = theirs.len() / digest::FAMILIES;
            let learns = vote.components.edges != unchanged_edges_hash(shape);
            let blocks = digest::block_count(shape.nodes);
            let (held, mut inboxes) = match own.take() {
                Some((words, inboxes)) if words.len() == theirs.len() => (Some(words), inboxes),
                _ => (None, vec![0u8; run::to_usize(shape.inbox_section_bytes())]),
            };
            // The runs of blocks to take of family `index`: those that differ, or all.
            let wanted = |index: usize| -> Vec<Range<u64>> {
                let words = index * family..(index + 1) * family;
                match &held {
                    Some(held) => differing_blocks(&held[words.clone()], &theirs[words]),
                    None => iter::once(0..blocks).collect(),
                }
            };
            let mut bytes = (theirs.len() * size_of::<u32>()) as u64;
            let mut whole = shape.node_section_bytes() + shape.inbox_section_bytes();
            let per_edge_node = shape.edges_per_node * shape.edge_bytes();
            let per_inbox = u64::from(shape.channels) * INBOX_VALUE_BYTES;
            let mut sections = vec![(0, Section::Nodes, "nodes", NODE_BYTES)];
            if learns {
                whole += shape.edge_section_bytes();
                sections.push((2, Section::Edges, "edges", per_edge_node));
            }
            let mut complete = true;
            'sections: for (index, section, name, per_node) in sections {
                let url = format!("/replica/state?tick={tick}&section={name}");
                for run in wanted(index) {
                    let end = (run.end * digest::BLOCK_NODES).min(shape.nodes) * per_node;
                    let mut at = run.start * digest::BLOCK_NODES * per_node;
                    while at < end {
                        let length = run::to_usize(end - at).min(PIECE_BYTES);
                        let piece =
                            self.download_from(&peer, Kind::State, &url, run::to_usize(at), length);
                        let Some(piece) = piece else {
                            complete = false;
                            break 'sections;
                        };
                        file.write_at(section, at, &piece)?;
                        at += piece.len() as u64;
                        bytes += piece.len() as u64;
                    }
                }
            }
            if complete {
                let url = format!("/replica/state?tick={tick}&section=inboxes");
                for run in wanted(1) {
                    let first = run.start * digest::BLOCK_NODES * per_inbox;
                    let end = (run.end * digest::BLOCK_NODES).min(shape.nodes) * per_inbox;
                    let range = run::to_usize_range(&(first..end));
                    let piece =
                        self.download_from(&peer, Kind::State, &url, range.start, range.len());
                    match (piece, inboxes.get_mut(range)) {
                        (Some(piece), Some(held)) => {
                            bytes += piece.len() as u64;
                            held.copy_from_slice(&piece);
                        }
                        _ => complete = false,
                    }
                }
            }
            // The file was changed: whatever it held whole, it holds no more until what is in
            // it now is found to be the committed result.
            if complete && words_in_file(file, shape, learns, &inboxes)? == theirs {
                let mut state = self.shared.state();
                state.taken += 1;
                state.taken_whole += whole;
                state.taken_bytes += bytes;
                let text = format!(
                    "took the result of tick {tick} from replica {peer}: {} of its {} over the \
                     link",
                    progress::human_bytes(bytes),
                    progress::human_bytes(whole)
                );
                let at = state.completed;
                state.events.add(events::Kind::Warning, at, text);
                return Ok(Some(TakenInFile {
                    tick,
                    inboxes,
                    words: theirs,
                }));
            }
            self.shared.tell(
                events::Kind::Warning,
                &format!(
                    "replica {peer} gave no result of tick {tick}, or one that isn't the committed \
                 one: left out"
                ),
            );
        }
        Ok(None)
    }

    /// Takes the result of a tick of this replica's shard, `from` or later, from a replica of
    /// its group that holds one, and checks it against the committed votes: the tick, the node
    /// records after it, what the shard's own edges sent in it, and the edge records if the
    /// votes say the tick changed them. `None` if no replica that
    /// answers holds a committed result yet; asking makes them keep the next one. `base` is a
    /// state held here, if any: it is used up by the first replica that is asked for blocks.
    fn fetch_result(
        &mut self,
        from: u64,
        base: &mut Option<Base>,
    ) -> gpu::Result<Option<Snapshot>> {
        let shape = self.shared.shape;
        for (peer, tick, vote) in self.held_results(from)? {
            let learns = vote.components.edges != unchanged_edges_hash(shape);
            let mut whole = shape.node_section_bytes() + shape.inbox_section_bytes();
            if learns {
                whole += shape.edge_section_bytes();
            }
            // First the blocks that differ from a state held here, if there is one; the whole
            // result if that doesn't give the committed one.
            let mut taken: Option<(Snapshot, u64)> = None;
            if let Some(own) = base.take() {
                taken = self.fetch_blocks(&peer, tick, &vote, own);
            }
            if taken.is_none() {
                taken = self.fetch_whole(&peer, tick, &vote);
            }
            let Some((snapshot, bytes)) = taken else {
                self.shared.tell(
                    events::Kind::Warning,
                    &format!(
                        "replica {peer} gave no result of tick {tick}, or one that isn't the \
                     committed one: left out"
                    ),
                );
                continue;
            };
            let mut state = self.shared.state();
            state.taken += 1;
            state.taken_whole += whole;
            state.taken_bytes += bytes;
            let text = format!(
                "took the result of tick {tick} from replica {peer}: {} of its {} over the link",
                progress::human_bytes(bytes),
                progress::human_bytes(whole)
            );
            let at = state.completed;
            state.events.add(events::Kind::Warning, at, text);
            return Ok(Some(snapshot));
        }
        Ok(None)
    }

    /// The whole result of tick `tick` from `peer`, checked against the committed `vote`, and
    /// the bytes that came.
    fn fetch_whole(&mut self, peer: &str, tick: u64, vote: &Vote) -> Option<(Snapshot, u64)> {
        let shape = self.shared.shape;
        let url = format!("/replica/state?tick={tick}&section=");
        let nodes_len = run::to_usize(shape.node_section_bytes());
        let inbox_len = run::to_usize(shape.inbox_section_bytes());
        let nodes = self.download(peer, Kind::State, &format!("{url}nodes"), nodes_len)?;
        let inboxes = self.download(peer, Kind::State, &format!("{url}inboxes"), inbox_len)?;
        // The committed votes say whether ticks change the edges (a model that learns).
        let edges = if vote.components.edges == unchanged_edges_hash(shape) {
            None
        } else {
            let edges_len = run::to_usize(shape.edge_section_bytes());
            Some(self.download(peer, Kind::State, &format!("{url}edges"), edges_len)?)
        };
        let words = verified_words(shape, vote, &nodes, &inboxes, edges.as_deref())?;
        let bytes = nodes.len() + inboxes.len() + edges.as_ref().map_or(0, Vec::len);
        let snapshot = Snapshot {
            tick,
            nodes,
            inboxes,
            edges,
            words,
            kept: None,
        };
        Some((snapshot, bytes as u64))
    }

    /// The result of tick `tick` made of `own`, a state held here, and the blocks of it that
    /// `peer`'s digest words say differ; checked whole against the committed `vote`. With it,
    /// the bytes that came. `None` if that doesn't give the committed result.
    fn fetch_blocks(
        &mut self,
        peer: &str,
        tick: u64,
        vote: &Vote,
        mut own: Base,
    ) -> Option<(Snapshot, u64)> {
        let shape = self.shared.shape;
        let learns = vote.components.edges != unchanged_edges_hash(shape);
        if learns != own.edges.is_some() {
            return None;
        }
        let family = digest::block_count(shape.nodes) as usize * digest::BLOCK_WORDS;
        if own.words.len() != digest::FAMILIES * family {
            return None;
        }
        // The words are the peer's word: only those the committed vote names are compared.
        let theirs = self.fetch_words(peer, tick, vote)?;
        let mut bytes = (theirs.len() * size_of::<u32>()) as u64;
        let per_edge_node = shape.edges_per_node * shape.edge_bytes();
        let per_inbox = u64::from(shape.channels) * INBOX_VALUE_BYTES;
        let sections = [
            ("nodes", NODE_BYTES, Some(&mut own.nodes)),
            ("inboxes", per_inbox, Some(&mut own.inboxes)),
            ("edges", per_edge_node, own.edges.as_mut()),
        ];
        for (index, (name, per_node, held)) in sections.into_iter().enumerate() {
            let Some(held) = held else {
                continue;
            };
            let words = index * family..(index + 1) * family;
            let url = format!("/replica/state?tick={tick}&section={name}");
            for blocks in differing_blocks(&own.words[words.clone()], &theirs[words.clone()]) {
                let first = blocks.start * digest::BLOCK_NODES;
                let end = (blocks.end * digest::BLOCK_NODES).min(shape.nodes);
                let range = run::to_usize_range(&(first * per_node..end * per_node));
                let piece =
                    self.download_from(peer, Kind::State, &url, range.start, range.len())?;
                bytes += piece.len() as u64;
                held.get_mut(range)?.copy_from_slice(&piece);
            }
        }
        let words = verified_words(shape, vote, &own.nodes, &own.inboxes, own.edges.as_deref())?;
        let snapshot = Snapshot {
            tick,
            nodes: own.nodes,
            inboxes: own.inboxes,
            edges: own.edges,
            words,
            kept: None,
        };
        Some((snapshot, bytes))
    }

    /// Tells every other replica to stop the run, with the reason.
    fn abort_all(&mut self, reason: &str) {
        for peer in self.peers_for(self.shared.own.shard) {
            self.send(&peer, Kind::Control, "/replica/abort", reason.as_bytes());
        }
    }
}

/// How a wait for a committed tick ended.
enum Awaited {
    Committed(Box<Vote>),
    /// The replica's shard went on without it: what it waits for won't come.
    Behind,
    /// The votes for the tick of the replica's own shard can't give a quorum: the tick is
    /// computed again, as this attempt.
    Again(u32),
}

/// The run of one replica, on the main thread.
struct ReplicaRun<'a> {
    client: Client<'a>,
    identity: &'a Identity,
    interrupt: &'a Interrupt,
    file: GraphFile,
    plan: Plan,
    processor: ChunkProcessor<'a>,
    nodes: Vec<u8>,
    /// Shared with the monitor's thread unless the model learns: then this run alone holds
    /// them, and changes them.
    edges: Arc<Vec<u8>>,
    /// The `file` tier: the records are in the file and nowhere else (`nodes` and `edges` are
    /// empty), a tick reads and writes them a chunk at a time, and the file is "being written"
    /// from the first tick until a write at a barrier made it whole. A result the others ask
    /// for is copied to a file of its own (`keep_in_file`).
    in_file: bool,
    /// Whether the file's status is "complete".
    file_whole: bool,
    /// The whole shard is one chunk that stays on the GPU.
    resident: bool,
    ranges: Vec<Range<u64>>,
    /// One queue per other replica, emptied by a thread of its own: a replica that can't be
    /// reached delays nobody else's votes.
    senders: Vec<(String, Sender<Arc<Vec<u8>>>)>,
    /// Where a queue for a replica that a new manifest adds goes, to get its thread.
    pushers: Sender<(String, Receiver<Arc<Vec<u8>>>)>,
    /// The manifest the replica was started with: a file `<that>.next` beside it is the
    /// manifest the run goes on with (`look_for_next_manifest`).
    manifest_path: PathBuf,
    /// The hash of a next manifest this replica can't follow, so that it says so once.
    refused: Option<digest::Hash>,
    /// The tick whose result is on the GPU and in `nodes`, not yet mixed with what other
    /// shards sent.
    result: Option<u64>,
    stop_requested: bool,
    delay: Option<Duration>,
    lie_from: Option<u64>,
    fault_at: Option<u64>,
    /// Which computation of the tick the result in place is of (see `vote::Tally`), and the
    /// tick this replica last voted for.
    attempt: u32,
    voted: Option<u64>,
    /// The digest of the result this replica last computed.
    own_digest: Option<digest::Hash>,
    /// The tick count the replicas of the run had reached when this one started.
    frontier: u64,
    rejoining: bool,
    /// Whether the tick under way is one the others completed, computed here from the log.
    replaying: bool,
    /// The records before the running tick, in a run that computes a tick again when no
    /// quorum agrees on it.
    before: Option<Before>,
    /// The digest words of the result in place (see `result`), while this replica holds it
    /// whole: its own of a tick it computed to the end, or one it took.
    words: Option<Vec<u32>>,
    /// The tick count the file holds.
    written: u64,
    low_disk: bool,
    /// The outputs of the nodes in tick `outputs_of`, for the monitor. A shard that is one
    /// chunk leaves them on the GPU until they are asked for.
    outputs: Vec<u8>,
    /// The tick this replica last computed with its outputs kept.
    outputs_of: Option<u64>,
    feeds: Feeds,
}

/// The records of a shard before a tick: the edges only of a model that learns.
#[derive(Default)]
struct Before {
    nodes: Vec<u8>,
    edges: Option<Vec<u8>>,
}

/// What a replica takes from outside and writes besides its file: `--input`, `--record` and
/// `--record-outputs`.
#[derive(Default)]
struct Feeds {
    inputs: Option<Inputs>,
    /// The recording of the shard's node records after every tick.
    nodes: Option<Recorder>,
    /// The recording of the outputs of every tick.
    outputs: Option<Recorder>,
    /// The tick whose frame was written last.
    recorded: Option<u64>,
}

/// How long a replica goes without progress before it gives up.
fn give_up_after() -> Duration {
    match hook(GIVE_UP_MS) {
        Ok(Some(milliseconds)) => Duration::from_millis(milliseconds),
        _ => GIVE_UP_AFTER,
    }
}

fn hook(name: &str) -> gpu::Result<Option<u64>> {
    match env::var(name) {
        Ok(text) => text
            .parse()
            .map(Some)
            .map_err(|_| format!("{name} must be a number, got '{text}'").into()),
        Err(_) => Ok(None),
    }
}

impl ReplicaRun<'_> {
    fn shared(&self) -> &Shared {
        self.client.shared
    }

    /// The `file` tier: marks the file "being written" before the first change since it was
    /// last whole, and synced, as every overwrite.
    fn mark_writing(&mut self) -> gpu::Result<()> {
        if self.in_file && self.file_whole {
            let file = &mut self.file;
            let path = file.path().to_path_buf();
            self.interrupt
                .start_overwrite_of(&path, || file.set_status(Status::Writing))?;
            self.file_whole = false;
        }
        Ok(())
    }

    /// The edge records of a model that learns as they are now, read back from the GPU when
    /// the shard is one chunk that stays there.
    fn learned_edges(&mut self) -> gpu::Result<&[u8]> {
        if self.resident {
            let edges = Arc::get_mut(&mut self.edges)
                .expect("the edges of a model that learns are shared with nobody");
            self.processor.read_edges(edges)?;
        }
        Ok(&self.edges)
    }

    fn path(&self) -> String {
        self.file.path().display().to_string()
    }

    /// The error a run that can't go on ends with: `reason`, and where the file was left.
    fn stopped(&self, reason: &str) -> Box<dyn Error> {
        self.shared()
            .note(events::Kind::Warning, &format!("stopped: {reason}"));
        self.shared().keep_history(self.file.path());
        if self.in_file && !self.file_whole {
            return format!(
                "{reason}; {} is left as the tick under way made it (the file tier), marked \
                 \"being written\": spikke sync brings it to a committed tick",
                self.path()
            )
            .into();
        }
        format!(
            "{reason}; {} is at tick {}, as last written",
            self.path(),
            self.written
        )
        .into()
    }

    /// Fails if another replica stopped the run or proved a replica dishonest.
    fn check(&mut self) -> gpu::Result<()> {
        let (aborted, evidence) = {
            let state = self.shared().state();
            (state.aborted.clone(), state.evidence.clone())
        };
        if let Some(evidence) = evidence {
            let reason = evidence.describe();
            self.client.abort_all(&reason);
            return Err(self.stopped(&reason));
        }
        match aborted {
            Some(reason) => Err(self.stopped(&reason)),
            None => Ok(()),
        }
    }

    /// Stops the run for everyone with `reason`, and returns the error to end with.
    fn fail(&mut self, reason: &str) -> Box<dyn Error> {
        self.client.abort_all(reason);
        self.stopped(reason)
    }

    fn set_phase(&self, phase: &'static str) {
        self.shared().state().phase = phase;
    }

    /// What a waiting replica does between looks: starts the stop on Ctrl-C, and keeps the
    /// result of the tick for replicas that asked for it.
    fn housekeeping(&mut self) -> gpu::Result<()> {
        if self.interrupt.is_set() && !self.stop_requested {
            self.request_stop();
        }
        let kept_at = self.shared().state().kept_at;
        if kept_at.is_none_or(|at| at.elapsed() > KEEP_HISTORY_EVERY) {
            self.shared().keep_history(self.file.path());
        }
        self.keep_snapshot(false)
    }

    /// Copies the result of the tick, while it is still apart from what other shards sent,
    /// for the replicas that ask for it. Only when one asked, when one of the group voted for
    /// another result, or `always`.
    fn keep_snapshot(&mut self, always: bool) -> gpu::Result<()> {
        let Some(tick) = self.result else {
            return Ok(());
        };
        // Only a committed result is kept: one that isn't could be nobody's, and would take
        // the place of the last one a replica that joins can go on from.
        if !self.committed_elsewhere(tick)? {
            return Ok(());
        }
        {
            let state = self.shared().state();
            let held = state
                .snapshot
                .as_ref()
                .is_some_and(|held| held.tick == tick);
            // A replica of the group that voted for another result will ask for this one, and
            // takes only the blocks that differ if it is of the same tick as its own.
            let own = self.shared().own.shard;
            let key = self.identity.public_key();
            let votes = state.tally.votes(own, tick);
            let mine = votes.iter().filter(|vote| vote.replica == key);
            let mine = mine.max_by_key(|vote| vote.attempt);
            let disagreed = mine.is_some_and(|mine| {
                let same = votes.iter().filter(|vote| vote.attempt == mine.attempt);
                same.into_iter().any(|vote| vote.digest != mine.digest)
            });
            if held || !(state.snapshot_wanted || always || disagreed) {
                return Ok(());
            }
        }
        if self.resident {
            self.processor.read_nodes(&mut self.nodes)?;
        }
        let mut inboxes = vec![0u8; run::to_usize(self.shared().shape.inbox_section_bytes())];
        self.processor.read_next_inboxes(&mut inboxes)?;
        let edges = if self.processor.learns() && !self.in_file {
            Some(self.learned_edges()?.to_vec())
        } else {
            None
        };
        let kept = if self.in_file {
            match self.keep_in_file() {
                Ok(kept) => Some(kept),
                Err(err) => {
                    eprintln!(
                        "WARNING: the result of tick {tick} isn't kept for the other replicas: \
                         {err}"
                    );
                    return Ok(());
                }
            }
        } else {
            None
        };
        let snapshot = Snapshot {
            tick,
            nodes: self.nodes.clone(),
            inboxes,
            edges,
            words: self.words.clone().unwrap_or_default(),
            kept,
        };
        let mut state = self.shared().state();
        state.snapshot = Some(Arc::new(snapshot));
        state.snapshot_wanted = false;
        Ok(())
    }

    /// The `file` tier: copies the node records, and the edge records of a model that learns,
    /// from the replica's file to a new file beside it, for the replicas that ask for this
    /// result while the next ticks change the replica's file. The copy has no name: it is
    /// gone when nobody holds it any more, also if the run dies.
    fn keep_in_file(&mut self) -> gpu::Result<File> {
        use std::os::unix::fs::FileExt;
        let shape = self.shared().shape;
        let path = self.file.path();
        let name = path
            .file_name()
            .map_or_else(Default::default, |name| name.to_os_string());
        let mut beside = name;
        beside.push(format!(".result.{}", std::process::id()));
        let beside = path.with_file_name(beside);
        let kept = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&beside)
            .map_err(|e| format!("creating {}: {e}", beside.display()))?;
        fs::remove_file(&beside).map_err(|e| format!("removing {}: {e}", beside.display()))?;
        let mut sections = vec![(Section::Nodes, shape.node_section_bytes())];
        if self.processor.learns() {
            sections.push((Section::Edges, shape.edge_section_bytes()));
        }
        let mut buf: Vec<u8> = Vec::new();
        let mut written = 0u64;
        for (section, size) in sections {
            let mut at = 0u64;
            while at < size {
                buf.resize(run::to_usize(size - at).min(IO_SLICE_BYTES), 0);
                self.file.read_at(section, at, &mut buf)?;
                kept.write_all_at(&buf, written)
                    .map_err(|e| format!("copying the result beside {}: {e}", path.display()))?;
                at += buf.len() as u64;
                written += buf.len() as u64;
            }
        }
        Ok(kept)
    }

    /// Copies the shard for the monitor, when it asked for records a moment ago. Only between
    /// two ticks: the copy is what a file written now would hold.
    fn keep_view(&mut self) -> gpu::Result<()> {
        let tick = self.processor.tick();
        {
            let mut state = self.shared().state();
            let wanted = state
                .view_wanted
                .is_some_and(|at| at.elapsed() < VIEW_WANTED_FOR);
            if !wanted {
                state.view = None;
                state.view_checked = None;
                return Ok(());
            }
            // The file tier holds no copy to show: the monitor is told so at once.
            if self.in_file {
                state.view = None;
                state.view_checked = Some(Instant::now());
                drop(state);
                self.shared().changed.notify_all();
                return Ok(());
            }
            let current = state.view.as_ref().is_some_and(|view| view.tick == tick);
            let recent = state
                .view_checked
                .is_some_and(|checked| checked.elapsed() < VIEW_EVERY);
            if current {
                state.view_checked = Some(Instant::now());
            }
            if current || (recent && state.view.is_some()) {
                drop(state);
                self.shared().changed.notify_all();
                return Ok(());
            }
        }
        if self.resident {
            self.processor.read_nodes(&mut self.nodes)?;
        }
        let mut inboxes = vec![0u8; run::to_usize(self.shared().shape.inbox_section_bytes())];
        self.processor.read_inboxes(&mut inboxes)?;
        let outputs = if tick > 0 && self.outputs_of == Some(tick - 1) {
            if self.resident {
                self.processor.read_outputs(&mut self.outputs)?;
            }
            Some(self.outputs.clone())
        } else {
            None
        };
        let edges = if self.processor.learns() {
            Some(self.learned_edges()?.to_vec())
        } else {
            None
        };
        let view = View {
            tick,
            nodes: self.nodes.clone(),
            inboxes,
            outputs,
            edges,
        };
        let mut state = self.shared().state();
        state.view = Some(Arc::new(view));
        state.view_checked = Some(Instant::now());
        drop(state);
        self.shared().changed.notify_all();
        Ok(())
    }

    /// Ctrl-C: asks every replica to hold, takes the furthest tick any of them is in, and
    /// makes that the tick everyone stops at, so the files of a network end at the same tick.
    fn request_stop(&mut self) {
        self.stop_requested = true;
        let mut last = {
            let mut state = self.shared().state();
            state.hold = Some(Instant::now());
            state.completed + u64::from(state.in_tick)
        };
        let peers = self.client.peers_for(self.shared().own.shard);
        for peer in &peers {
            let tick = self
                .client
                .send(peer, Kind::Control, "/replica/hold", b"")
                .and_then(|answer| serde_json::from_slice::<Value>(&answer.body).ok())
                .and_then(|value| value["tick"].as_u64());
            last = last.max(tick.unwrap_or(0));
        }
        eprintln!("stopping every replica after tick {last}…");
        let stopping = format!("a Ctrl-C here: every replica stops after tick {last}");
        self.shared().note(events::Kind::Run, &stopping);
        for peer in &peers {
            let url = format!("/replica/stop?tick={last}");
            self.client.send(peer, Kind::Control, &url, b"");
        }
        let mut state = self.shared().state();
        state.stop_at = Some(last);
        state.hold = None;
    }

    /// Whether the run is being stopped (here or by another replica).
    fn is_stopping(&self) -> bool {
        self.stop_requested || self.shared().state().stop_at.is_some()
    }

    /// Waits until tick `tick` of shard `shard` is committed.
    fn await_commit(&mut self, shard: u32, tick: u64) -> gpu::Result<Awaited> {
        let own = self.shared().own.shard;
        let rule = self.shared().rule(shard, tick);
        let (quorum, size) = (rule.quorum, rule.size);
        let started = Instant::now();
        let mut pulled = Instant::now();
        let mut reported = Instant::now();
        let mut pulls = 0u32;
        loop {
            self.check()?;
            if let Some(vote) = self.client.committed(shard, tick)? {
                return Ok(Awaited::Committed(Box::new(vote)));
            }
            let (attempt, possible, behind, votes) = {
                let state = self.shared().state();
                let later = state
                    .tally
                    .last_committed(own, |tick| self.shared().rule(own, tick));
                (
                    state.tally.attempt(shard, tick, rule),
                    state.tally.can_commit(shard, tick, rule),
                    later.is_some_and(|later| later > tick),
                    self.describe_votes(&state, shard, tick),
                )
            };
            if !possible {
                let reason = format!(
                    "tick {tick} of shard {shard} can't be committed: its {size} replica(s) \
                     voted and no {quorum} of them for the same result{} ({votes})",
                    if rule.retries > 0 {
                        ", also when they computed it again"
                    } else {
                        ""
                    }
                );
                return Err(self.fail(&reason));
            }
            // No quorum can come of the votes for this replica's result: its shard computes
            // the tick again.
            if shard == own && self.voted == Some(tick) && attempt > self.attempt {
                return Ok(Awaited::Again(attempt));
            }
            if behind && started.elapsed() > STALE_AFTER {
                return Ok(Awaited::Behind);
            }
            if self.is_stopping() && started.elapsed() > give_up_after() {
                return Err(self.stopped(&format!(
                    "the run is stopping and tick {tick} of shard {shard} has no quorum ({votes})"
                )));
            }
            self.housekeeping()?;
            if pulled.elapsed() > PULL_EVERY {
                pulls += 1;
                self.client.pull_votes(shard, tick, pulls.is_multiple_of(4));
                pulled = Instant::now();
            }
            if reported.elapsed() > REPORT_EVERY {
                eprintln!(
                    "waiting for {quorum} equal vote(s) for tick {tick} of shard {shard}: {votes}"
                );
                reported = Instant::now();
            }
            let state = self.shared().state();
            drop(
                self.shared()
                    .changed
                    .wait_timeout(state, WAIT)
                    .unwrap_or_else(PoisonError::into_inner),
            );
        }
    }

    fn describe_votes(&self, state: &State, shard: u32, tick: u64) -> String {
        let manifest = self.shared().manifest();
        let votes: Vec<String> = state
            .tally
            .votes(shard, tick)
            .iter()
            .map(|vote| {
                let name = manifest
                    .replica_with(&vote.replica)
                    .map_or("?", |replica| replica.name.as_str());
                let again = if vote.attempt > 0 {
                    format!(" (computed again, {})", vote.attempt)
                } else {
                    String::new()
                };
                format!("{name} {}{again}", &digest::hex(&vote.digest)[..12])
            })
            .collect();
        if votes.is_empty() {
            "no votes yet".to_string()
        } else {
            votes.join(", ")
        }
    }

    /// Whether tick `tick` of this replica's shard is committed by votes of others.
    fn committed_elsewhere(&self, tick: u64) -> gpu::Result<bool> {
        Ok(self
            .client
            .committed(self.shared().own.shard, tick)?
            .is_some())
    }

    /// The `file` tier: one chunk of the tick, read from the file and written back to it. The
    /// edges are written only when the model learns.
    fn tick_chunk_in_file(&mut self, chunk: &Range<u64>, bytes: &ChunkBytes) -> gpu::Result<()> {
        let mut nodes = vec![0u8; run::to_usize_range(&bytes.nodes).len()];
        let mut edges = vec![0u8; run::to_usize_range(&bytes.edges).len()];
        let sections = [
            (Section::Nodes, bytes.nodes.start, &mut nodes),
            (Section::Edges, bytes.edges.start, &mut edges),
        ];
        for (section, start, buf) in sections {
            let mut at = start;
            for slice in buf.chunks_mut(IO_SLICE_BYTES) {
                self.file.read_at(section, at, slice)?;
                at += slice.len() as u64;
            }
        }
        self.processor
            .tick_chunk_learning(chunk.start, &mut nodes, &mut edges)?;
        let learned = self.processor.learns().then_some(&edges);
        let sections = [
            (Section::Nodes, bytes.nodes.start, Some(&nodes)),
            (Section::Edges, bytes.edges.start, learned),
        ];
        for (section, start, buf) in sections {
            let mut at = start;
            for slice in buf.into_iter().flat_map(|buf| buf.chunks(IO_SLICE_BYTES)) {
                self.file.write_at(section, at, slice)?;
                at += slice.len() as u64;
            }
        }
        Ok(())
    }

    /// Copies the records as they are before a tick, to compute it again from if no quorum
    /// agrees on it. Only in a run whose manifest sets `retries`.
    fn keep_before(&mut self) -> gpu::Result<()> {
        if self.resident {
            self.processor.read_nodes(&mut self.nodes)?;
        }
        let edges = if self.processor.learns() {
            Some(self.learned_edges()?.to_vec())
        } else {
            None
        };
        let before = self.before.get_or_insert_default();
        before.nodes.clone_from(&self.nodes);
        before.edges = edges;
        Ok(())
    }

    /// Computes tick `tick` again, as attempt `attempt`, from the records as they were before
    /// it, and votes for the new result. `false` as [`ReplicaRun::compute`].
    fn compute_again(&mut self, tick: u64, attempt: u32) -> gpu::Result<bool> {
        self.shared().tell(
            events::Kind::Warning,
            &format!(
                "WARNING: no quorum of shard {} agrees on tick {tick}: computing it again \
             (attempt {} of {})",
                self.shared().own.shard,
                attempt + 1,
                self.shared().manifest().retries + 1
            ),
        );
        let before = self
            .before
            .as_ref()
            .ok_or("the records before the tick weren't kept")?;
        self.nodes.clone_from(&before.nodes);
        if let Some(edges) = &before.edges {
            self.edges = Arc::new(edges.clone());
        }
        if self.resident {
            self.processor.upload(0, &self.nodes, &self.edges)?;
        }
        self.processor.abandon_tick()?;
        self.result = None;
        self.attempt = attempt;
        self.compute(tick)
    }

    /// Computes tick `tick` and votes for the result. `false` if the tick was committed by
    /// others while it ran here, and the work was dropped.
    fn compute(&mut self, tick: u64) -> gpu::Result<bool> {
        self.set_phase("computing");
        if let Some(delay) = self.delay {
            thread::sleep(delay);
        }
        let shape = self.shared().shape;
        self.outputs_of = None;
        self.words = None;
        if self.attempt == 0 && self.shared().manifest().retries > 0 {
            self.keep_before()?;
        }
        if self.in_file {
            self.mark_writing()?;
        }
        let mut kept = self.resident;
        if self.resident {
            self.processor.run_tick()?;
        } else {
            // The outputs of a chunk are gone with the next one: kept while the monitor looks.
            let watched = {
                let state = self.shared().state();
                let wanted = state.view_wanted;
                wanted.is_some_and(|at| at.elapsed() < VIEW_WANTED_FOR)
            } || self.feeds.outputs.is_some();
            kept = watched;
            for chunk in self.plan.chunks(shape) {
                let bytes = ChunkBytes::new(shape, &chunk);
                if self.in_file {
                    self.tick_chunk_in_file(&chunk, &bytes)?;
                } else if self.processor.learns() {
                    let nodes = &mut self.nodes[run::to_usize_range(&bytes.nodes)];
                    let edges = run::to_usize_range(&bytes.edges);
                    let own = Arc::get_mut(&mut self.edges)
                        .expect("the edges of a model that learns are shared with nobody");
                    self.processor
                        .tick_chunk_learning(chunk.start, nodes, &mut own[edges])?;
                } else {
                    let nodes = &mut self.nodes[run::to_usize_range(&bytes.nodes)];
                    let edges = run::to_usize_range(&bytes.edges);
                    self.processor
                        .tick_chunk(chunk.start, nodes, &self.edges[edges])?;
                }
                if watched {
                    let room = chunk.start * OUTPUT_BYTES..chunk.end * OUTPUT_BYTES;
                    self.processor
                        .read_outputs(&mut self.outputs[run::to_usize_range(&room)])?;
                }
                // "Stop": a tick someone else's result already stands for isn't finished here,
                // unless this replica is behind and computes the ticks it missed.
                if !self.replaying && self.committed_elsewhere(tick)? {
                    drop(self.processor.take_sent());
                    return Ok(false);
                }
            }
        }
        let own = self.shared().own.shard;
        let sent = self.processor.take_sent();
        let batches = batches_of(&sent, &self.ranges)?;
        let mut words = self.processor.seal()?;
        let family = words.len() / digest::FAMILIES;
        if self.fault_at.take_if(|at| *at == tick).is_some() {
            self.fault(&mut words[..family])?;
        }
        let mut nodes = words_hash(&words[..family]);
        let inboxes = words_hash(&words[family..2 * family]);
        let edges = words_hash(&words[2 * family..]);
        if self.lie_from.is_some_and(|from| tick >= from) {
            nodes[0] ^= 1;
        }
        let components = Components {
            batches: batches.iter().map(|batch| Batch::of(batch)).collect(),
            nodes,
            inboxes,
            edges,
        };
        let vote = Vote::sign(
            self.identity,
            shape.network,
            own,
            tick,
            self.attempt,
            components,
        )?;
        let encoded = Arc::new(vote.encode());
        let votes = {
            let members = self.shared().members();
            let listed = members.manifest_at(tick).replica_with(&vote.replica);
            listed.is_some_and(|replica| replica.shard == own)
        };
        self.own_digest = Some(vote.digest);
        {
            let mut state = self.shared().state();
            state.signals_out += sent.len() as u64;
            for (to, batch) in (0u32..).zip(batches) {
                if to != own {
                    state.batches.insert((tick, own, to), Arc::new(batch));
                }
            }
            // A replica that computes a tick from before the manifest that lists it has no
            // vote in that tick: its result is only compared with the committed one.
            if votes && let Err(evidence) = state.tally.add(vote) {
                state.evidence.get_or_insert(evidence);
            }
        }
        for (_, sender) in self.senders.iter().filter(|_| votes) {
            // A queue whose thread is gone has nobody to send to any more.
            let _ = sender.send(Arc::clone(&encoded));
        }
        if kept {
            self.outputs_of = Some(tick);
        }
        self.words = Some(words);
        self.result = Some(tick);
        self.voted = Some(tick);
        Ok(true)
    }

    /// The test hook [`FAULT_AT_TICK`]: flips a bit of the last node record of the result in
    /// place, and makes `node_words` those of the records as they are then.
    fn fault(&mut self, node_words: &mut [u32]) -> gpu::Result<()> {
        if self.in_file {
            return Ok(());
        }
        if self.resident {
            self.processor.read_nodes(&mut self.nodes)?;
            if self.processor.learns() {
                self.learned_edges()?;
            }
        }
        if let Some(byte) = self.nodes.last_mut() {
            *byte ^= 1;
        }
        if self.resident {
            self.processor.upload(0, &self.nodes, &self.edges)?;
        }
        node_words.copy_from_slice(&digest::node_words(&self.nodes));
        Ok(())
    }

    /// The state this replica holds whole, if it does: what a result it takes is compared
    /// with, so that only the blocks that differ come.
    fn base(&mut self) -> gpu::Result<Option<Base>> {
        let Some(words) = self.words.take() else {
            return Ok(None);
        };
        if self.resident {
            self.processor.read_nodes(&mut self.nodes)?;
        }
        let mut inboxes = vec![0u8; run::to_usize(self.shared().shape.inbox_section_bytes())];
        self.processor.read_next_inboxes(&mut inboxes)?;
        let edges = if self.processor.learns() {
            Some(self.learned_edges()?.to_vec())
        } else {
            None
        };
        Ok(Some(Base {
            words,
            nodes: self.nodes.clone(),
            inboxes,
            edges,
        }))
    }

    /// Takes the result of tick `from` or a later one from the replica's group in place of
    /// computing it, and returns the tick it is of.
    fn catch_up(&mut self, from: u64) -> gpu::Result<u64> {
        self.set_phase("catching up");
        if self.in_file {
            return self.catch_up_in_file(from);
        }
        let mut base = self.base()?;
        self.result = None;
        let started = Instant::now();
        loop {
            self.check()?;
            if self.interrupt.is_set() && !self.stop_requested {
                self.request_stop();
            }
            if let Some(snapshot) = self.client.fetch_result(from, &mut base)? {
                self.nodes = snapshot.nodes;
                if let Some(edges) = snapshot.edges {
                    self.edges = Arc::new(edges);
                }
                if self.resident {
                    self.processor.upload(0, &self.nodes, &self.edges)?;
                }
                self.processor.set_next_inboxes(&snapshot.inboxes)?;
                self.processor.set_tick(snapshot.tick);
                drop(self.processor.take_sent());
                self.words = Some(snapshot.words);
                self.result = Some(snapshot.tick);
                return Ok(snapshot.tick);
            }
            if started.elapsed() > give_up_after() {
                return Err(self.stopped(&format!(
                    "shard {} went on to tick {from} without this replica, and no replica of it \
                     gave the result: run spikke sync when one is up",
                    self.shared().own.shard
                )));
            }
            thread::sleep(WAIT);
        }
    }

    /// [`ReplicaRun::catch_up`] in the `file` tier: what comes goes into the file.
    fn catch_up_in_file(&mut self, from: u64) -> gpu::Result<u64> {
        // What the file holds whole, if anything: this replica's own result of a tick.
        let mut own = match self.words.take() {
            Some(words) => {
                let shape = self.shared().shape;
                let mut inboxes = vec![0u8; run::to_usize(shape.inbox_section_bytes())];
                self.processor.read_next_inboxes(&mut inboxes)?;
                Some((words, inboxes))
            }
            None => None,
        };
        self.result = None;
        self.mark_writing()?;
        let started = Instant::now();
        loop {
            self.check()?;
            if self.interrupt.is_set() && !self.stop_requested {
                self.request_stop();
            }
            let taken = self
                .client
                .fetch_result_in_file(from, &mut self.file, &mut own)?;
            if let Some(taken) = taken {
                self.processor.set_next_inboxes(&taken.inboxes)?;
                self.processor.set_tick(taken.tick);
                drop(self.processor.take_sent());
                self.words = Some(taken.words);
                self.result = Some(taken.tick);
                return Ok(taken.tick);
            }
            if started.elapsed() > give_up_after() {
                return Err(self.stopped(&format!(
                    "shard {} went on to tick {from} without this replica, and no replica of it \
                     gave the result: run spikke sync when one is up",
                    self.shared().own.shard
                )));
            }
            thread::sleep(WAIT);
        }
    }

    /// The barrier of tick `tick`, whose result of this shard is in place: waits for the tick
    /// of every other shard to be committed, takes what they sent, and ends the tick. `false`
    /// if the network went on without this replica and what it needs is gone.
    fn barrier(&mut self, tick: u64) -> gpu::Result<bool> {
        self.set_phase("at the barrier");
        let own = self.shared().own.shard;
        let mut incoming: Vec<Arc<Vec<u8>>> = Vec::new();
        for shard in (0..self.shared().manifest().shards()).filter(|&shard| shard != own) {
            let vote = match self.await_commit(shard, tick)? {
                Awaited::Committed(vote) => vote,
                Awaited::Behind => return Ok(false),
                Awaited::Again(_) => {
                    unreachable!("a replica computes only the ticks of its own shard again")
                }
            };
            if vote.components.batches[own as usize].count == 0 {
                continue;
            }
            let started = Instant::now();
            let batch = loop {
                if let Some(batch) = self.client.fetch_batch(shard, tick, &vote) {
                    break batch;
                }
                self.check()?;
                self.housekeeping()?;
                let later = {
                    let state = self.shared().state();
                    state
                        .tally
                        .last_committed(own, |tick| self.shared().rule(own, tick))
                };
                if later.is_some_and(|later| later > tick) {
                    return Ok(false);
                }
                if started.elapsed() > give_up_after() {
                    return Err(self.stopped(&format!(
                        "no replica gave the signals of tick {tick} from shard {shard}"
                    )));
                }
                thread::sleep(WAIT);
            };
            incoming.push(batch);
        }
        // The last tick's result stays for the replicas that are still on their way to it.
        let last = {
            let state = self.shared().state();
            Some(tick + 1) == state.end || Some(tick + 1) == state.stop_at
        };
        let alone = self.shared().manifest().group(own).count() == 1;
        // So does the last result under a manifest, for the replicas the next one adds.
        let changing = {
            let state = self.shared().state();
            state
                .next
                .as_ref()
                .is_some_and(|(_, from)| *from == tick + 1)
        };
        self.keep_snapshot((last && !alone) || changing)?;
        let mut signals = 0u64;
        for batch in incoming {
            let records = records_of(&batch).ok_or("a committed batch isn't whole records")?;
            signals += records.len() as u64;
            self.processor.deliver(&records)?;
        }
        self.record(tick)?;
        // What the nodes read from outside in the next tick. A file never holds it: see
        // `write_file`.
        if let Some(inputs) = &self.feeds.inputs {
            let shape = self.client.shared.shape;
            self.processor.deliver(&inputs.incoming(tick + 1, shape))?;
        }
        self.result = None;
        self.words = None;
        self.processor.end_tick()?;
        self.shared().state().signals_in += signals;
        Ok(true)
    }

    /// Adds the frame of tick `tick`, whose result is in place, to the recordings. A recording
    /// has a frame for every tick from its first on, so one ends where this replica took a
    /// later tick's result in place of computing every tick, and the outputs' with the first
    /// tick it didn't compute itself.
    fn record(&mut self, tick: u64) -> gpu::Result<()> {
        if self.feeds.nodes.is_none() && self.feeds.outputs.is_none() {
            return Ok(());
        }
        let shape = self.client.shared.shape;
        let gap = self.feeds.recorded.is_some_and(|last| tick != last + 1);
        let first = self.feeds.recorded.is_none();
        self.feeds.recorded = Some(tick);
        if (gap || self.outputs_of != Some(tick))
            && let Some(recorder) = self.feeds.outputs.take()
        {
            self.shared().tell(
                events::Kind::Warning,
                &format!(
                    "WARNING: this replica took the result of tick {tick} from its group, which \
                 comes without outputs: their recording ends with {} tick(s)",
                    recorder.finish()?
                ),
            );
        }
        if gap && let Some(recorder) = self.feeds.nodes.take() {
            self.shared().tell(
                events::Kind::Warning,
                &format!(
                    "WARNING: this replica went on to tick {tick} with a result of its group: the \
                 recording ends with {} tick(s)",
                    recorder.finish()?
                ),
            );
        }
        if let Some(recorder) = &mut self.feeds.nodes {
            if self.resident {
                self.processor.read_nodes(&mut self.nodes)?;
            }
            if first {
                recorder.set_first_tick(tick)?;
            }
            if self.in_file {
                let mut nodes: Vec<u8> = Vec::new();
                for chunk in self.plan.chunks(shape) {
                    let bytes = ChunkBytes::new(shape, &chunk);
                    nodes.resize(run::to_usize_range(&bytes.nodes).len(), 0);
                    self.file
                        .read_at(Section::Nodes, bytes.nodes.start, &mut nodes)?;
                    recorder.records(shape.first_node + chunk.start, &nodes)?;
                }
            } else {
                recorder.records(shape.first_node, &self.nodes)?;
            }
            recorder.end_tick()?;
        }
        if let Some(recorder) = &mut self.feeds.outputs {
            if self.resident {
                self.processor.read_outputs(&mut self.outputs)?;
            }
            if first {
                recorder.set_first_tick(tick)?;
            }
            recorder.records(shape.first_node, &self.outputs)?;
            recorder.end_tick()?;
        }
        Ok(())
    }

    /// Whether this replica is still rejoining at tick `tick`: the replicas of the run had
    /// completed the tick when it joined them, or committed it while it computed the ticks
    /// before. It computes such ticks itself. Once it has caught up, a tick committed before
    /// it got there is taken from its group instead (see `compute`): it is only slower.
    fn is_behind(&mut self, tick: u64) -> gpu::Result<bool> {
        if self.frontier <= tick {
            self.rejoining = self.rejoining && self.committed_elsewhere(tick)?;
        }
        Ok(self.rejoining)
    }

    /// Whether the committed votes for tick `tick` of every shard can still be had: asks for
    /// those not held. With them a replica that is behind computes the tick itself, and takes
    /// what the other shards sent in it as at any barrier.
    fn log_reaches(&mut self, tick: u64) -> gpu::Result<bool> {
        for shard in 0..self.shared().manifest().shards() {
            if self.client.committed(shard, tick)?.is_none() {
                self.client.pull_votes(shard, tick, true);
            }
            if self.client.committed(shard, tick)?.is_none() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// One tick, from wherever this replica is to the end of a barrier.
    fn tick(&mut self) -> gpu::Result<()> {
        let own = self.shared().own.shard;
        let mut tick = self.processor.tick();
        self.attempt = 0;
        self.voted = None;
        // A tick the others completed is computed here from the log, when the log reaches
        // back to it. A tick that was only committed while this replica was on its way to it
        // is not: its result is there to take.
        let behind = self.is_behind(tick)?;
        let replaying = behind && self.log_reaches(tick)?;
        if replaying && !self.replaying {
            let text = format!("behind the others: computing the ticks from {tick} from the log");
            self.shared().note(events::Kind::Warning, &text);
        }
        self.replaying = replaying;
        // Behind and out of the log's reach: nothing to compute, a result to take.
        let mut in_place = (self.replaying || (!behind && !self.committed_elsewhere(tick)?))
            && self.compute(tick)?;
        while in_place {
            self.set_phase("waiting for a quorum");
            match self.await_commit(own, tick)? {
                Awaited::Committed(vote) => {
                    let mine = self.own_digest;
                    if mine != Some(vote.digest) {
                        self.shared().tell(events::Kind::Warning, &format!(
                            "WARNING: this replica's result of tick {tick} is not the committed \
                             one: taking the committed result from its group"
                        ));
                        in_place = false;
                    }
                    break;
                }
                Awaited::Behind => in_place = false,
                Awaited::Again(attempt) => in_place = self.compute_again(tick, attempt)?,
            }
        }
        loop {
            if !in_place {
                self.replaying = false;
                self.rejoining = false;
                tick = self.catch_up(tick)?;
            }
            if self.barrier(tick)? {
                return Ok(());
            }
            // What this tick needed is gone: only a later result helps.
            tick += 1;
            in_place = false;
        }
    }

    /// Writes the state the replica is at over its file: node records, inboxes and the tick,
    /// and the edge records of a model that learns, with the status flag set first and cleared after the sync.
    fn write_file(&mut self) -> gpu::Result<()> {
        self.set_phase("writing its file");
        let shape = self.shared().shape;
        if self.resident {
            self.processor.read_nodes(&mut self.nodes)?;
        }
        let mut inboxes = vec![0u8; run::to_usize(shape.inbox_section_bytes())];
        self.processor.read_inboxes(&mut inboxes)?;
        let tick = self.processor.tick();
        // The inboxes on the GPU hold what the next tick reads from outside; a file doesn't.
        if let Some(inputs) = &self.feeds.inputs {
            inputs.remove_from_inboxes(tick, shape, &mut inboxes);
        }
        if self.in_file {
            // The records are in the file already: the inboxes and the tick make it whole.
            self.mark_writing()?;
            let shown = self.path();
            let corrupted = |err: Box<dyn Error>| format!("{err}; {shown} is corrupted");
            let file = &mut self.file;
            let mut write = || -> gpu::Result<()> {
                let mut at = 0u64;
                for slice in inboxes.chunks(IO_SLICE_BYTES) {
                    file.write_at(Section::Inboxes, at, slice)?;
                    at += slice.len() as u64;
                }
                file.set_tick(tick)?;
                file.sync()
            };
            write().map_err(corrupted)?;
            let path = file.path().to_path_buf();
            self.interrupt
                .complete_file_of(&path, || file.set_status(Status::Complete))
                .map_err(corrupted)?;
            self.file_whole = true;
            self.written = tick;
            self.wrote(tick);
            return Ok(());
        }
        let learns = self.processor.learns();
        if learns {
            self.learned_edges()?;
        }
        let edges: Option<&[u8]> = learns.then_some(self.edges.as_slice());
        write_state(
            &mut self.file,
            self.interrupt,
            &self.nodes,
            edges,
            &inboxes,
            tick,
        )?;
        self.written = tick;
        self.wrote(tick);
        Ok(())
    }

    /// Tells the monitor's page that the file holds tick count `tick`.
    fn wrote(&self, tick: u64) {
        let text = format!("wrote {} at tick {tick}", self.path());
        self.shared().note(events::Kind::Run, &text);
        self.shared().keep_history(self.file.path());
    }

    /// Runs ticks until the end the replicas agreed on, or the tick a Ctrl-C stopped them at.
    fn ticks(&mut self) -> gpu::Result<()> {
        loop {
            let checkpoint = self.shared().manifest().checkpoint;
            self.check()?;
            if self.interrupt.is_set() && !self.stop_requested {
                self.request_stop();
            }
            self.keep_view()?;
            let tick = self.processor.tick();
            {
                let mut state = self.shared().state();
                let last = state.end.into_iter().chain(state.stop_at).min();
                if last.is_some_and(|last| tick >= last) {
                    return Ok(());
                }
                if let Some(since) = state.hold {
                    if since.elapsed() < HOLD_FOR {
                        state.phase = "holding";
                        drop(
                            self.shared()
                                .changed
                                .wait_timeout(state, WAIT)
                                .unwrap_or_else(PoisonError::into_inner),
                        );
                        continue;
                    }
                    state.hold = None;
                }
            }
            // Between two ticks is where the run can go on with another manifest.
            if let Some(next) = self.next_manifest(tick)
                && tick >= next.from
            {
                self.change_manifest(next, tick)?;
                continue;
            }
            self.shared().state().in_tick = true;
            self.tick()?;
            let completed = self.processor.tick();
            {
                let mut state = self.shared().state();
                state.completed = completed;
                state.in_tick = false;
                // The log: what a replica that is behind computes the ticks it missed from.
                let oldest = completed.saturating_sub(self.client.shared.manifest().log);
                state.tally.forget_before(oldest);
                state.batches = state.batches.split_off(&(oldest, 0, 0));
                let stale = completed.saturating_sub(KEEP_TICKS);
                if state
                    .snapshot
                    .as_ref()
                    .is_some_and(|held| held.tick < stale)
                {
                    state.snapshot = None;
                }
                if self.replaying {
                    state.replayed += 1;
                }
            }
            if checkpoint > 0 && completed.is_multiple_of(checkpoint) {
                self.write_file()?;
            }
        }
    }

    /// The manifest the run goes on with, if the replica was given one it can follow: the
    /// file `<manifest>.next` beside the one it was started with. That file is the only way a
    /// run's replicas change: whoever can write it on this machine is who started the replica.
    /// A file this replica can't follow is refused with the reason, once.
    fn next_manifest(&mut self, tick: u64) -> Option<Manifest> {
        let mut path = self.manifest_path.clone().into_os_string();
        path.push(".next");
        let path = PathBuf::from(path);
        let Ok(text) = fs::read_to_string(&path) else {
            self.shared().state().next = None;
            return None;
        };
        let shown = path.display();
        let current = self.shared().manifest();
        let checked = Manifest::parse(&text)
            .map_err(|e| e.to_string())
            .and_then(|next| {
                let own = &self.shared().own;
                can_follow(&next, &current, own, tick, self.in_file).map(|()| next)
            });
        match checked {
            Ok(next) if next.hash() == current.hash() => {
                self.shared().state().next = None;
                None
            }
            Ok(next) => {
                let hash = digest::hex(&next.hash());
                self.shared().state().next = Some((hash, next.from));
                Some(next)
            }
            Err(reason) => {
                let hash = digest::sha256(&[text.as_bytes()]);
                if self.refused.replace(hash) != Some(hash) {
                    self.shared().tell(
                        events::Kind::Warning,
                        &format!(
                            "WARNING: {shown} is not taken as the run's next manifest: {reason}"
                        ),
                    );
                }
                self.shared().state().next = None;
                None
            }
        }
    }

    /// The run goes on with `next` from tick `tick`, which this replica is about to start.
    /// First every replica that is in both manifests must hold `next` too: until then this
    /// one starts no tick, so that no tick is computed under two manifests. Then the manifest
    /// and the link are replaced; a replica that `next` doesn't list ends its run here.
    fn change_manifest(&mut self, next: Manifest, tick: u64) -> gpu::Result<()> {
        self.set_phase("changing the manifest");
        let hash = digest::hex(&next.hash());
        let current = self.shared().manifest();
        let own = self.shared().own.clone();
        let staying: Vec<String> = current
            .replicas
            .iter()
            .filter(|replica| replica.name != own.name)
            .filter(|replica| next.replica_with(&replica.key).is_some())
            .map(|replica| replica.name.clone())
            .collect();
        let mut reported = Instant::now();
        loop {
            self.check()?;
            if self.interrupt.is_set() && !self.stop_requested {
                self.request_stop();
            }
            // A stop that was agreed on, or another file in the place of this one: back to
            // the loop that decides what comes next.
            let still = self.next_manifest(tick).map(|next| next.hash());
            if self.is_stopping() || still != Some(next.hash()) {
                return Ok(());
            }
            let mut waiting: Vec<&str> = Vec::new();
            for peer in &staying {
                let status: Option<Value> = self
                    .client
                    .ask(peer, Kind::Status, "/replica/status")
                    .and_then(|answer| serde_json::from_slice(&answer.body).ok());
                let holds = status.is_some_and(|status| {
                    let held = [status["manifest"].as_str(), status["next"].as_str()];
                    held.contains(&Some(hash.as_str()))
                });
                if !holds {
                    waiting.push(peer);
                }
            }
            if waiting.is_empty() {
                break;
            }
            if reported.elapsed() > REPORT_EVERY {
                eprintln!(
                    "waiting for replica(s) {} to be given the manifest that holds from tick {} \
                     ({})",
                    waiting.join(", "),
                    next.from,
                    &hash[..12]
                );
                reported = Instant::now();
            }
            thread::sleep(Duration::from_millis(100));
        }
        if next.replica_with(&own.key).is_none() {
            self.shared().tell(
                events::Kind::Members,
                &format!(
                    "the manifest that holds from tick {tick} doesn't list this replica: it leaves \
                 the run"
                ),
            );
            let mut state = self.shared().state();
            state.end = Some(tick);
            state.next = None;
            return Ok(());
        }
        let peers = next.peers_of(&own.name);
        let link = Link::try_new(self.identity, peers.clone())?;
        // Queues, and so threads, for the replicas that are new; those that left lose theirs.
        self.senders
            .retain(|(name, _)| peers.iter().any(|peer| peer.name == *name));
        for peer in &peers {
            if self.senders.iter().any(|(name, _)| *name == peer.name) {
                continue;
            }
            let (sender, queue) = mpsc::channel::<Arc<Vec<u8>>>();
            let _ = self.pushers.send((peer.name.clone(), queue));
            self.senders.push((peer.name.clone(), sender));
        }
        let replicas = next.replicas.len();
        let members = Arc::new(Members::new(next, link, Some(current)));
        *self
            .shared()
            .members
            .write()
            .unwrap_or_else(PoisonError::into_inner) = members;
        self.shared().state().next = None;
        self.client.down.clear();
        self.shared().tell(
            events::Kind::Members,
            &format!(
                "from tick {tick} the run goes on with the manifest {}: {replicas} replica(s)",
                &hash[..12]
            ),
        );
        Ok(())
    }

    /// Waits for the other replicas to tell where they are, until every shard has a quorum of
    /// replicas at the same tick, and sets the tick count the run ends at.
    fn start(&mut self, ticks: u64) -> gpu::Result<()> {
        let mine = self.processor.tick();
        let manifest = self.client.shared.manifest();
        let peers = self.client.peers_for(self.client.shared.own.shard);
        let mut reported = Instant::now();
        let started = Instant::now();
        let grace = hook(START_GRACE_MS)?.map_or(START_GRACE, Duration::from_millis);
        loop {
            if self.interrupt.is_set() {
                return Err(format!("interrupted: {} unchanged", self.path()).into());
            }
            self.check()?;
            self.keep_view()?;
            let mut absent: Vec<&str> = Vec::new();
            let mut present: Vec<(u32, u64)> = vec![(self.client.shared.own.shard, mine)];
            let mut running: Option<u64> = None;
            for peer in &peers {
                let Some(status) = self
                    .client
                    .ask(peer, Kind::Status, "/replica/status")
                    .and_then(|answer| serde_json::from_slice::<Value>(&answer.body).ok())
                else {
                    absent.push(peer);
                    continue;
                };
                if status["manifest"].as_str() != Some(&self.client.shared.manifest_hash()) {
                    return Err(format!(
                        "replica {peer} runs with another manifest: every replica of a run \
                         needs the same one"
                    )
                    .into());
                }
                if status["inputs"].as_str() != self.client.shared.inputs.as_deref() {
                    // The others would wait for this replica: they are told why it won't come.
                    let reason = format!(
                        "replicas {peer} and {} run with other signals from outside: every \
                         replica of a run needs the same --input, or none",
                        self.client.shared.own.name
                    );
                    self.client.abort_all(&reason);
                    return Err(reason.into());
                }
                let (Some(shard), Some(tick)) = (status["shard"].as_u64(), status["tick"].as_u64())
                else {
                    continue;
                };
                present.push((shard as u32, tick));
                running = running.or(status["end"].as_u64());
            }
            let first = present.iter().map(|&(_, tick)| tick).max().unwrap_or(mine);
            let missing: Vec<String> = (0..manifest.shards())
                .filter(|&shard| {
                    let ready = present.iter().filter(|&&at| at == (shard, first)).count();
                    ready < manifest.quorum(shard)
                })
                .map(|shard| shard.to_string())
                .collect();
            let end = match running {
                Some(end) => Some(end),
                // A manifest that takes over a run under way starts none.
                None if missing.is_empty()
                    && manifest.from <= first
                    && (absent.is_empty() || started.elapsed() > grace) =>
                {
                    if !absent.is_empty() {
                        self.client.shared.tell(
                            events::Kind::Members,
                            &format!(
                                "starting without replica(s) {}: they join when they are up",
                                absent.join(", ")
                            ),
                        );
                    }
                    Some(first.checked_add(ticks).ok_or_else(|| {
                        format!("at tick {first}, {ticks} more don't fit the counter")
                    })?)
                }
                None => None,
            };
            if let Some(end) = end {
                if running.is_some() {
                    self.client.shared.tell(
                        events::Kind::Run,
                        &format!("joining a run that is under way, until tick {end}"),
                    );
                } else {
                    self.client.shared.tell(
                        events::Kind::Run,
                        &format!(
                            "every shard has its quorum at tick {first}: running until tick {end}"
                        ),
                    );
                }
                self.client.shared.state().end = Some(end);
                self.frontier = first;
                self.rejoining = first > mine;
                return Ok(());
            }
            if reported.elapsed() > Duration::from_secs(5) && !missing.is_empty() {
                eprintln!(
                    "waiting for a quorum of replicas at tick {first} of shard(s) {}",
                    missing.join(", ")
                );
                reported = Instant::now();
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    /// Stays for the replicas that haven't reached the tick this one finished at: they may
    /// still need its votes, its batches or its result.
    fn linger(&mut self) {
        self.set_phase("finished");
        self.shared().keep_history(self.file.path());
        let done = self.processor.tick();
        let peers = self.client.peers_for(self.shared().own.shard);
        let started = Instant::now();
        while started.elapsed() < give_up_after() {
            // The monitor is shown the end of the run for as long as the replica is there.
            if let Err(err) = self.keep_view() {
                eprintln!("WARNING: no view for the monitor: {err}");
            }
            let mut waiting = false;
            let mut silent = false;
            for peer in &peers {
                let tick = self
                    .client
                    .ask(peer, Kind::Status, "/replica/status")
                    .and_then(|answer| serde_json::from_slice::<Value>(&answer.body).ok())
                    .and_then(|status| status["tick"].as_u64());
                match tick {
                    Some(tick) if tick < done => waiting = true,
                    Some(_) => {}
                    None => silent = true,
                }
            }
            // A replica that doesn't answer has finished, or never started.
            if !waiting && (!silent || started.elapsed() > LINGER_FOR) {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Writes `nodes`, `inboxes` and `tick` over `file`, and `edges` if a tick changed them: the status flag is set to "being written"
/// and synced first, and cleared only after the final sync.
fn write_state(
    file: &mut GraphFile,
    interrupt: &Interrupt,
    nodes: &[u8],
    edges: Option<&[u8]>,
    inboxes: &[u8],
    tick: u64,
) -> gpu::Result<()> {
    let shown = file.path().display().to_string();
    interrupt.note_existing_file(file.path());
    interrupt.start_overwrite(|| file.set_status(Status::Writing))?;
    let corrupted = |err: Box<dyn Error>| format!("{err}; {shown} is corrupted");
    let mut write = || -> gpu::Result<()> {
        let sections = [
            (Section::Nodes, Some(nodes)),
            (Section::Edges, edges),
            (Section::Inboxes, Some(inboxes)),
        ];
        for (section, bytes) in sections {
            let Some(bytes) = bytes else {
                continue;
            };
            let mut at = 0u64;
            for slice in bytes.chunks(IO_SLICE_BYTES) {
                file.write_at(section, at, slice)?;
                at += slice.len() as u64;
            }
        }
        file.set_tick(tick)?;
        file.sync()
    };
    write().map_err(corrupted)?;
    interrupt
        .complete_file(|| file.set_status(Status::Complete))
        .map_err(corrupted)?;
    Ok(())
}

/// Whether a replica that runs by `current` as `own`, and is about to start tick `tick`, can
/// go on with `next`: the reason if it can't.
fn can_follow(
    next: &Manifest,
    current: &Manifest,
    own: &Replica,
    tick: u64,
    in_file: bool,
) -> Result<(), String> {
    if next.hash() == current.hash() {
        return Ok(());
    }
    if next.network != current.network || next.shards() != current.shards() {
        return Err(format!(
            "it is of network {:016x} in {} shard(s), the run of {:016x} in {}",
            next.network,
            next.shards(),
            current.network,
            current.shards()
        ));
    }
    if next.from == 0 {
        return Err("it has no 'from TICK' line, the tick it holds from".to_string());
    }
    if next.from < tick {
        return Err(format!(
            "it holds from tick {}, and this replica is at tick {tick} already: give every \
             replica one with a later tick",
            next.from
        ));
    }
    if let Some(listed) = next.replica_with(&own.key)
        && listed != own
    {
        return Err(format!(
            "it lists this replica as '{}' of shard {} at {}: a replica keeps its name, shard \
             and address while it runs",
            listed.name, listed.shard, listed.address
        ));
    }
    if in_file && next.retries > 0 {
        return Err("it sets retries, which a replica in the file tier can't follow".to_string());
    }
    Ok(())
}

/// Reads the manifest and the key, and finds this replica in the manifest by its key.
/// The manifest a run went by before `manifest`, which takes over at a tick: the file beside
/// it without the `.next` its name ends with, where the other machines of the run have it too.
/// `None` when there is no such file: then every tick is judged by `manifest`.
fn previous_manifest(path: &Path, manifest: &Manifest) -> Option<Manifest> {
    let before = path.to_str()?.strip_suffix(".next")?;
    if manifest.from == 0 {
        return None;
    }
    let text = fs::read_to_string(before).ok()?;
    let previous = Manifest::parse(&text).ok()?;
    let fits = previous.network == manifest.network && previous.shards() == manifest.shards();
    fits.then_some(previous)
}

fn load(options: &ReplicaOptions) -> gpu::Result<(Manifest, Identity, Replica)> {
    let shown = options.manifest.display();
    let text =
        fs::read_to_string(&options.manifest).map_err(|e| format!("reading {shown}: {e}"))?;
    let manifest = Manifest::parse(&text).map_err(|e| format!("{shown}: {e}"))?;
    let identity = Identity::load(&options.identity)?;
    let own = manifest
        .replica_with(&identity.public_key())
        .ok_or_else(|| {
            format!(
                "{shown} lists no replica with the key of {} ({})",
                options.identity.display(),
                identity.public_key()
            )
        })?
        .clone();
    Ok((manifest, identity, own))
}

/// Checks that the graph of `shape` in `path` is the shard the manifest gives the replica.
fn check_shard(path: &Path, shape: Shape, manifest: &Manifest, own: &Replica) -> gpu::Result<()> {
    let shown = path.display();
    if shape.network != manifest.network {
        return Err(format!(
            "{shown} is of network {:016x}, the manifest of network {:016x}",
            shape.network, manifest.network
        )
        .into());
    }
    if shape.shard.count() != manifest.shards() || shape.shard.index() != own.shard {
        return Err(format!(
            "{shown} is shard {} and the manifest makes '{}' a replica of shard {}/{}",
            shape.shard,
            own.name,
            own.shard,
            manifest.shards()
        )
        .into());
    }
    Ok(())
}

/// Accepts connections until `stop` is raised, answering each on a thread of its own.
fn accept<'scope>(
    scope: &'scope Scope<'scope, '_>,
    socket: &'scope TcpListener,
    shared: &'scope Shared,
    stop: &'scope AtomicBool,
    open: &'scope Mutex<usize>,
) {
    while !stop.load(Ordering::SeqCst) {
        let stream = match socket.accept() {
            Ok((stream, _)) => stream,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(2));
                continue;
            }
            Err(_) => continue,
        };
        {
            let mut open = open.lock().unwrap_or_else(PoisonError::into_inner);
            if *open >= MAX_CONNECTIONS {
                continue;
            }
            *open += 1;
        }
        scope.spawn(move || {
            // A connection is kept for the next question while the run goes on and there is
            // room for new callers.
            let keep = || {
                !stop.load(Ordering::SeqCst)
                    && *open.lock().unwrap_or_else(PoisonError::into_inner) <= MAX_CONNECTIONS / 2
            };
            // A caller without a listed key, or one that went away, is not an error of ours.
            let _ = answer(stream, shared, &keep);
            *open.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        });
    }
}

fn answer(stream: TcpStream, shared: &Shared, keep: &dyn Fn() -> bool) -> io::Result<()> {
    // The listener doesn't block, and on some systems an accepted socket inherits that.
    stream.set_nonblocking(false)?;
    // Who may ask is the manifest's to say, as it is when the connection comes.
    let members = shared.members();
    members
        .link
        .answer_questions(stream, keep, |question| shared.respond(&question))
}

/// Sends the votes queued for `peer` until the queue is closed.
fn push_votes(peer: &str, queue: &Receiver<Arc<Vec<u8>>>, shared: &Shared) {
    for votes in queue {
        // A replica that can't be reached from here gets the votes when it asks for them,
        // directly or through another replica.
        let sent = shared.direct(peer, "/replica/vote", Some(votes.as_slice()));
        if sent.is_ok() {
            shared.state().traffic.sent(peer, Kind::Vote, votes.len());
        }
    }
}

/// Runs `ticks` ticks of the shard in `path` as one replica of the run `replica` describes.
pub fn run(
    path: &Path,
    ticks: u64,
    options: &Options,
    replica: &ReplicaOptions,
) -> gpu::Result<()> {
    let shown = path.display();
    let (manifest, identity, own) = load(replica)?;
    let shape = GraphFile::check_readable(path)?;
    let file = GraphFile::open(path)?;
    check_shard(path, shape, &manifest, &own)?;
    let model = run::load_model_of(path, shape, options)?;
    let first_tick = file.tick();

    let gpu = Gpu::try_new(options.adapter.as_deref())?;
    let limits = gpu.plan_limits();
    let budgets = Budgets::resolve(
        &limits,
        system::total_ram_bytes(),
        options.ram_budget,
        options.gpu_budget,
    );
    let plan = plan::plan(shape, &limits, &budgets)?;
    println!("Using {}", gpu.describe());
    run::print_graph(path, shape);
    run::print_model(shape, options, first_tick);
    run::print_plan(&plan, &budgets, shape);
    let in_file = plan.tier == Tier::File;
    let resident = plan.chunk_count == 1 && !in_file;
    if in_file && manifest.retries > 0 {
        return Err(format!(
            "{shown} doesn't fit the RAM budget ({}), and the manifest sets retries: to compute \
             a tick again a replica keeps the records before it, which the file tier has no room \
             for. Raise --ram-budget, split the network into more shards, or run without retries",
            progress::human_bytes(budgets.ram_bytes)
        )
        .into());
    }
    let free = system::free_disk_bytes(path)?;
    let low_disk = free < shape.file_len();
    if low_disk && !options.allow_low_disk {
        return Err(format!(
            "{shown} needs up to {} free to be overwritten safely (macOS snapshots can keep the \
             old blocks); {} free. Free up space, or pass --allow-low-disk to overwrite anyway.",
            progress::human_bytes(shape.file_len()),
            progress::human_bytes(free)
        )
        .into());
    }

    let address = replica.listen.as_deref().unwrap_or(&own.address);
    let socket = TcpListener::bind(address)
        .map_err(|e| format!("listening for the other replicas on {address}: {e}"))?;
    socket
        .set_nonblocking(true)
        .map_err(|e| format!("setting up the socket on {address}: {e}"))?;
    let link = Link::try_new(&identity, manifest.peers_of(&own.name))?;
    println!(
        "replica '{}' of shard {}/{}: quorum {} of {} replica(s), listening on {address}",
        own.name,
        own.shard,
        manifest.shards(),
        manifest.quorum(own.shard),
        manifest.group(own.shard).count()
    );

    let interrupt = Interrupt::install()?;
    interrupt.note_existing_file(path);
    let mut processor = ChunkProcessor::try_new(&gpu, shape, plan.chunk_nodes, &model, first_tick)?;
    // In the file tier the records stay in the file.
    let held = |bytes: u64| if in_file { 0 } else { run::to_usize(bytes) };
    let mut nodes = vec![0u8; held(shape.node_section_bytes())];
    let mut edges = vec![0u8; held(shape.edge_section_bytes())];
    let mut inboxes = vec![0u8; run::to_usize(shape.inbox_section_bytes())];
    let loaded = run::read_slices(
        &file,
        Section::Inboxes,
        0,
        &mut inboxes,
        IO_SLICE_BYTES,
        None,
        &interrupt,
    )?;
    if loaded == Transfer::Stopped
        || (!in_file
            && run::load_sections(&file, &plan, &mut nodes, &mut edges, &interrupt)?
                != Outcome::Finished)
    {
        return Err(format!("interrupted: {shown} unchanged").into());
    }
    let feeds = open_feeds(options, shape)?;
    if let Some(inputs) = &feeds.inputs {
        inputs.add_to_inboxes(first_tick, shape, &mut inboxes);
    }
    processor.set_inboxes(&inboxes)?;
    drop(inboxes);
    if resident {
        processor.upload(0, &nodes, &edges)?;
    }
    eprintln!(
        "WARNING: {shown} is {}{}. Interrupting {} (crash, power loss, a second Ctrl-C) leaves \
         it corrupted; spikke sync repairs it from the other replicas of its shard.{}",
        if in_file {
            "overwritten in place, tick by tick (the file tier), and made whole when the run ends"
        } else {
            "overwritten in place when the run ends"
        },
        if manifest.checkpoint > 0 {
            format!(" and every {} ticks", manifest.checkpoint)
        } else {
            String::new()
        },
        if in_file { "the run" } else { "a write" },
        if low_disk {
            " The disk may also fill up before a write finishes."
        } else {
            ""
        }
    );

    let about = About {
        tier: plan.tier.to_string(),
        adapter: gpu.describe(),
    };
    // The monitor's view is a convenience: a run goes on without it.
    let live = match Listener::open(path) {
        Ok(live) => Some(live),
        Err(err) => {
            eprintln!("WARNING: the monitor can't show this replica while it runs: {err}");
            None
        }
    };
    let edges = Arc::new(edges);
    let shown_edges: Option<Arc<Vec<u8>>> = (!model.learns && !in_file).then(|| Arc::clone(&edges));
    let shown_edges: Option<&[u8]> = shown_edges.as_ref().map(|edges| edges.as_slice());
    let previous = previous_manifest(&replica.manifest, &manifest);
    let mut shared = Shared::new(manifest, previous, link, own, shape, first_tick);
    shared.inputs = feeds.inputs.as_ref().map(Inputs::hash);
    shared.learns = model.learns;
    shared.restore_history(path);
    let stop = AtomicBool::new(false);
    let open = Mutex::new(0usize);
    let start = Instant::now();
    let peers = shared.manifest().peers_of(&shared.own.name);
    thread::scope(|scope| {
        let (shared, stop) = (&shared, &stop);
        scope.spawn(|| accept(scope, &socket, shared, stop, &open));
        if let Some(live) = &live {
            let about = &about;
            scope.spawn(move || {
                live.serve(stop, |request| shared.live(request, shown_edges, about))
            });
        }
        // A thread per other replica sends it this replica's votes; replicas that a new
        // manifest adds get theirs when it takes over.
        let (pushers, new_peers) = mpsc::channel::<(String, Receiver<Arc<Vec<u8>>>)>();
        scope.spawn(move || {
            for (peer, queue) in new_peers {
                scope.spawn(move || push_votes(&peer, &queue, shared));
            }
        });
        let mut senders: Vec<(String, Sender<Arc<Vec<u8>>>)> = Vec::new();
        for peer in peers {
            let (sender, queue) = mpsc::channel::<Arc<Vec<u8>>>();
            // The thread that starts them lives as long as `pushers`, which the run holds.
            let _ = pushers.send((peer.name.clone(), queue));
            senders.push((peer.name, sender));
        }
        let mut run = ReplicaRun {
            client: Client {
                shared,
                down: HashMap::new(),
                via: HashMap::new(),
                lost: HashMap::new(),
            },
            pushers,
            manifest_path: replica.manifest.clone(),
            refused: None,
            identity: &identity,
            interrupt: &interrupt,
            file,
            plan,
            processor,
            nodes,
            edges,
            in_file,
            file_whole: true,
            resident,
            ranges: shard_ranges(shape),
            senders,
            result: None,
            stop_requested: false,
            delay: None,
            lie_from: None,
            fault_at: None,
            attempt: 0,
            voted: None,
            own_digest: None,
            frontier: first_tick,
            rejoining: false,
            replaying: false,
            before: None,
            words: None,
            written: first_tick,
            low_disk,
            outputs: vec![0u8; run::to_usize(shape.nodes * OUTPUT_BYTES)],
            outputs_of: None,
            feeds,
        };
        let outcome = run_replica(&mut run, ticks, first_tick, start);
        // Closes the vote queues, which ends their threads, and the listener.
        drop(run);
        stop.store(true, Ordering::SeqCst);
        outcome
    })
}

/// Reads the input file and creates the recordings `options` name, for the shard of `shape`.
fn open_feeds(options: &Options, shape: Shape) -> gpu::Result<Feeds> {
    let inputs = match &options.input {
        Some(path) => {
            let total = shape.dimensions.node_count();
            let inputs = Inputs::load(path, total, shape.channels)?;
            println!(
                "input: the signals of {} ({})",
                path.display(),
                inputs.hash()
            );
            Some(inputs)
        }
        None => None,
    };
    let held = shape.first_node..shape.first_node + shape.nodes;
    let range = options.record_nodes.clone().unwrap_or(held.clone());
    if range.start < held.start || range.end > held.end {
        return Err(format!(
            "--record-nodes {}..{}: this replica holds nodes {}..{}",
            range.start, range.end, held.start, held.end
        )
        .into());
    }
    // The tick of the first frame is set when the run knows where it starts.
    let record = |path: Option<&PathBuf>, what: &str, record_bytes: u64| match path {
        Some(path) => {
            println!(
                "recording {what} {}..{} after every tick in {}",
                range.start,
                range.end,
                path.display()
            );
            Recorder::create(path, shape.network, range.clone(), 0, record_bytes).map(Some)
        }
        None => Ok(None),
    };
    Ok(Feeds {
        nodes: record(options.record.as_ref(), "nodes", NODE_BYTES)?,
        outputs: record(
            options.record_outputs.as_ref(),
            "the outputs of nodes",
            OUTPUT_BYTES,
        )?,
        inputs,
        recorded: None,
    })
}

fn run_replica(
    run: &mut ReplicaRun<'_>,
    ticks: u64,
    first_tick: u64,
    start: Instant,
) -> gpu::Result<()> {
    run.delay = hook(DELAY_MS)?.map(Duration::from_millis);
    run.lie_from = hook(LIE_FROM_TICK)?;
    run.fault_at = hook(FAULT_AT_TICK)?;
    let _ = run.low_disk;
    run.start(ticks)?;
    run.ticks()?;
    let last_tick = run.processor.tick();
    if run.written != last_tick {
        run.write_file()?;
    }
    if let Some(recorder) = run.feeds.nodes.take() {
        println!("recorded {} tick(s)", recorder.finish()?);
    }
    if let Some(recorder) = run.feeds.outputs.take() {
        println!("recorded the outputs of {} tick(s)", recorder.finish()?);
    }
    run.linger();
    let state = run.shared().state();
    let stopped = match state.stop_at {
        Some(at) if Some(at) != state.end => " (stopped by Ctrl-C on a replica)",
        _ => "",
    };
    let (received, sent) = state.traffic.totals();
    println!(
        "done: {} overwritten in {}: now at tick {last_tick}{stopped}, {} tick(s) from tick \
         {first_tick}, {} result(s) taken from other replicas{}, {} tick(s) computed from the \
         log, {} signals sent to other shards \
         and {} taken from them, {} sent and {} received over the link, {} question(s) asked \
         through other replicas and {} passed on for them, {} of those to a replica that \
         passed them on (GPU time {})",
        run.path(),
        progress::human_duration(start.elapsed()),
        last_tick - first_tick,
        state.taken,
        if state.taken > 0 {
            format!(
                " ({} of their {} over the link)",
                progress::human_bytes(state.taken_bytes),
                progress::human_bytes(state.taken_whole)
            )
        } else {
            String::new()
        },
        state.replayed,
        state.signals_out,
        state.signals_in,
        progress::human_bytes(sent.bytes),
        progress::human_bytes(received.bytes),
        state.through_relays,
        state.relayed,
        state.relayed_further,
        progress::human_duration(run.processor.gpu_time())
    );
    Ok(())
}

/// `spikke sync`: brings the shard file `path` to where the running replicas of its shard are,
/// without computing. Takes the result of their latest committed tick into the file, a piece at
/// a time (the shard needn't fit in RAM), reads the file back and compares it with the
/// committed votes, then adds what the other shards sent in that tick, checked the same way.
/// The file is unchanged until a replica holds a committed result, and "being written" from
/// then until it holds one whole.
pub fn sync(path: &Path, replica: &ReplicaOptions) -> gpu::Result<()> {
    let shown = path.display();
    let (manifest, identity, own) = load(replica)?;
    let mut file = GraphFile::open_for_repair(path)?;
    let shape = file.shape();
    check_shard(path, shape, &manifest, &own)?;
    let link = Link::try_new(&identity, manifest.peers_of(&own.name))?;
    let interrupt = Interrupt::install()?;
    let previous = previous_manifest(&replica.manifest, &manifest);
    let shared = Shared::new(manifest, previous, link, own, shape, file.tick());
    let mut client = Client {
        shared: &shared,
        down: HashMap::new(),
        via: HashMap::new(),
        lost: HashMap::new(),
    };
    let own = shared.own.shard;
    println!(
        "{shown}: shard {} of network {:016x}, at tick {}; asking the replicas of its shard",
        shape.shard,
        shape.network,
        file.tick()
    );
    let started = Instant::now();
    // Until a replica is found that holds a committed result, the file is as it was.
    while client.held_results(0)?.is_empty() {
        if interrupt.is_set() {
            return Err(format!("interrupted: {shown} unchanged").into());
        }
        if started.elapsed() > give_up_after() {
            return Err(format!(
                "no replica of the shard gave a committed result; {shown} unchanged. A sync \
                 needs a run of the shard's replicas under way"
            )
            .into());
        }
        thread::sleep(WAIT);
    }
    // From here on the records go from the link into the file, a piece at a time: the shard
    // is never held in memory, only its inboxes and digest words are. The file is "being
    // written" until it is found to hold a committed result.
    interrupt.note_existing_file(file.path());
    interrupt.start_overwrite(|| file.set_status(Status::Writing))?;
    let left = |what: &str| -> Box<dyn Error> {
        format!(
            "{what}; {shown} holds a part of a result and is marked \"being written\": run \
             spikke sync again when the shard's replicas are up"
        )
        .into()
    };
    // The result the file holds whole after a try that then lacked a batch: the next try
    // takes only the blocks that differ from it.
    let mut held: Option<(Vec<u32>, Vec<u8>)> = None;
    let (tick, inboxes) = 'found: loop {
        if interrupt.is_set() {
            return Err(left("interrupted"));
        }
        if started.elapsed() > give_up_after() {
            return Err(left(
                "no replica of the shard gave the rest of a committed result",
            ));
        }
        let Some(taken) = client.fetch_result_in_file(0, &mut file, &mut held)? else {
            thread::sleep(WAIT);
            continue;
        };
        // What the other shards sent in that tick, each checked against its shard's commit.
        let mut inboxes = taken.inboxes.clone();
        for shard in (0..shared.manifest().shards()).filter(|&shard| shard != own) {
            if client.committed(shard, taken.tick)?.is_none() {
                client.pull_votes(shard, taken.tick, true);
            }
            let batch = match client.committed(shard, taken.tick)? {
                Some(vote) if vote.components.batches[own as usize].count == 0 => continue,
                Some(vote) => client.fetch_batch(shard, taken.tick, &vote),
                None => None,
            };
            let Some(batch) = batch else {
                held = Some((taken.words, taken.inboxes));
                thread::sleep(WAIT);
                continue 'found;
            };
            add_to_inboxes(&mut inboxes, shape.channels, &batch);
        }
        break (taken.tick + 1, inboxes);
    };
    let corrupted = |err: Box<dyn Error>| format!("{err}; {shown} is corrupted");
    let mut write = || -> gpu::Result<()> {
        let mut at = 0u64;
        for slice in inboxes.chunks(IO_SLICE_BYTES) {
            file.write_at(Section::Inboxes, at, slice)?;
            at += slice.len() as u64;
        }
        file.set_tick(tick)?;
        file.sync()
    };
    write().map_err(corrupted)?;
    interrupt
        .complete_file(|| file.set_status(Status::Complete))
        .map_err(corrupted)?;
    println!(
        "done: {shown} is at tick {tick}, as {} replica(s) of its shard voted",
        shared.manifest().quorum(own)
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::Dimensions;

    #[test]
    fn a_next_manifest_is_followed_only_when_it_fits_the_run() {
        let key = |k: u8| format!("ed25519:{}", digest::hex(&[k; 32]));
        let text = |more: &str| {
            format!(
                "network abc\nreplica 0a 0 a:1 {}\nreplica 1a 1 a:2 {}\n{more}",
                key(1),
                key(2)
            )
        };
        let current = Manifest::parse(&text("")).expect("manifest");
        let own = current.replica_named("0a").expect("0a").clone();
        let parse = |more: &str| Manifest::parse(&text(more)).expect("manifest");
        let added = format!("replica 0b 0 a:3 {}\nfrom 50\n", key(3));
        assert_eq!(
            can_follow(&parse(&added), &current, &own, 50, false),
            Ok(())
        );
        assert_eq!(can_follow(&current, &current, &own, 50, false), Ok(()));
        let refused = |next: &Manifest, tick: u64, in_file: bool| {
            can_follow(next, &current, &own, tick, in_file).unwrap_err()
        };
        assert!(refused(&parse(&added), 51, false).contains("at tick 51 already"));
        assert!(refused(&parse("checkpoint 3\n"), 5, false).contains("no 'from TICK' line"));
        assert!(refused(&parse("from 9\nretries 1\n"), 5, true).contains("file tier"));
        let moved = text("from 9\n").replace("0a 0 a:1", "0a 0 b:1");
        let moved = Manifest::parse(&moved).expect("manifest");
        assert!(refused(&moved, 5, false).contains("keeps its name, shard and address"));
        let other = Manifest::parse(&text("from 9\n").replace("abc", "abd")).expect("manifest");
        assert!(refused(&other, 5, false).contains("of network"));
        // A manifest without this replica is followed: the replica leaves.
        let without = format!(
            "network abc\nreplica 0b 0 a:3 {}\nreplica 1a 1 a:2 {}\nfrom 9\n",
            key(3),
            key(2)
        );
        let without = Manifest::parse(&without).expect("manifest");
        assert_eq!(can_follow(&without, &current, &own, 5, false), Ok(()));
    }

    #[test]
    fn blocks_that_differ_come_as_runs() {
        let own: Vec<u32> = (0..6 * digest::BLOCK_WORDS as u32).collect();
        assert!(differing_blocks(&own, &own).is_empty());
        let mut theirs = own.clone();
        for block in [1, 2, 5] {
            theirs[block * digest::BLOCK_WORDS + 3] ^= 1;
        }
        assert_eq!(differing_blocks(&own, &theirs), [1..3, 5..6]);
    }

    #[test]
    fn batches_are_summed_sorted_and_local_to_the_receiving_shard() {
        let dimensions = Dimensions::try_new(&[10, 10]).unwrap();
        let shard = Shard::try_new(1, 4).unwrap();
        let shape = Shape::try_new_shard(dimensions, 2, shard, 7).expect("shape");
        let ranges = shard_ranges(shape);
        assert_eq!(ranges, [0..25, 25..50, 50..75, 75..100]);
        let signal = |to, channel, amount| Sent {
            to,
            channel,
            amount,
        };
        let sent = [
            signal(80, 0, 5),
            signal(3, 1, 2),
            signal(80, 0, -7),
            signal(76, 0, 1),
            signal(3, 0, 9),
            signal(74, 0, i32::MAX),
            signal(74, 0, 1),
        ];
        let batches = batches_of(&sent, &ranges).expect("batches");
        let records: Vec<Vec<(u32, u32, i32)>> = batches
            .iter()
            .map(|batch| {
                records_of(batch)
                    .expect("whole records")
                    .iter()
                    .map(|r| (r.node, r.channel, r.amount))
                    .collect()
            })
            .collect();
        assert_eq!(records[0], [(3, 0, 9), (3, 1, 2)]);
        assert!(records[1].is_empty());
        assert_eq!(records[2], [(24, 0, i32::MIN)]);
        assert_eq!(records[3], [(1, 0, 1), (5, 0, -2)]);
        // The order the GPU sent them in doesn't show.
        let mut reversed = sent;
        reversed.reverse();
        assert_eq!(batches_of(&reversed, &ranges).expect("batches"), batches);
        assert!(batches_of(&[signal(100, 0, 1)], &ranges).is_err());
        assert!(records_of(&[0u8; 13]).is_none());
    }

    #[test]
    fn a_batch_adds_to_inboxes_as_the_gpu_would() {
        let mut inboxes = vec![0u8; 3 * 2 * 4];
        inboxes[8..12].copy_from_slice(&5i32.to_le_bytes());
        let mut batch: Vec<u8> = Vec::new();
        for (node, channel, amount) in [(1u32, 0u32, -7i32), (2, 1, 3), (2, 2, 9), (9, 0, 1)] {
            batch.extend_from_slice(&node.to_le_bytes());
            batch.extend_from_slice(&channel.to_le_bytes());
            batch.extend_from_slice(&amount.to_le_bytes());
        }
        add_to_inboxes(&mut inboxes, 2, &batch);
        let values: Vec<i32> = inboxes
            .chunks_exact(4)
            .map(|v| i32::from_le_bytes(v.try_into().unwrap()))
            .collect();
        // A channel the model doesn't have and a node the file doesn't have are left out.
        assert_eq!(values, [0, 0, -2, 0, 0, 3]);
    }

    #[test]
    fn pieces_stay_inside_what_there_is() {
        let bytes: Vec<u8> = (0..10).collect();
        assert_eq!(piece(&bytes, 2, 3).body, [2, 3, 4]);
        assert_eq!(piece(&bytes, 8, 100).body, [8, 9]);
        assert!(piece(&bytes, 50, 1).body.is_empty());
        assert!(piece(&bytes, u64::MAX, u64::MAX).body.is_empty());
    }
}
