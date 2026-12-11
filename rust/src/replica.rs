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
use std::fs;
use std::io;
use std::net::{TcpListener, TcpStream};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, Scope};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::chunk_processor::{ChunkProcessor, Incoming, Sent};
use crate::cli::Options;
use crate::digest;
use crate::format::{Shape, Shard, Status};
use crate::gpu::{self, Gpu};
use crate::graph_file::{GraphFile, Section};
use crate::identity::Identity;
use crate::interrupt::Interrupt;
use crate::link::{Answer, Link, Question};
use crate::live::{Listener, Reply};
use crate::manifest::{Manifest, Replica};
use crate::monitor;
use crate::plan::{self, Budgets, Plan, Tier};
use crate::progress;
use crate::run::{self, ChunkBytes, IO_SLICE_BYTES, Outcome, Transfer};
use crate::system;
use crate::traffic::{self, Kind, PeerRow, Traffic};
use crate::vote::{BATCH_RECORD_BYTES, Batch, Components, Evidence, Tally, Vote};

/// Test-only hook: wait this many milliseconds before computing each tick, as a slow machine
/// would.
const DELAY_MS: &str = "SPIKKE_TEST_REPLICA_DELAY_MS";

/// Test-only hook: vote for a result this replica didn't compute, from this tick on.
const LIE_FROM_TICK: &str = "SPIKKE_TEST_REPLICA_LIE_FROM_TICK";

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
/// what the shard's own edges sent in it.
struct Snapshot {
    tick: u64,
    nodes: Vec<u8>,
    inboxes: Vec<u8>,
}

/// The shard between two ticks, for the monitor: the node records and the inboxes as a file
/// written then would hold them.
struct View {
    tick: u64,
    nodes: Vec<u8>,
    inboxes: Vec<u8>,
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
    /// Signals this replica's ticks sent to other shards, and took from them.
    signals_out: u64,
    signals_in: u64,
    /// Results taken from other replicas in place of computing them.
    taken: u64,
}

/// What every thread of a replica knows.
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    manifest: Manifest,
    manifest_hash: String,
    own: Replica,
    shape: Shape,
}

impl Shared {
    fn new(manifest: Manifest, own: Replica, shape: Shape, completed: u64) -> Shared {
        Shared {
            state: Mutex::new(State {
                completed,
                phase: "starting",
                ..State::default()
            }),
            changed: Condvar::new(),
            manifest_hash: digest::hex(&manifest.hash()),
            manifest,
            own,
            shape,
        }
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
        let mut state = self.state();
        let oldest = state.completed.saturating_sub(KEEP_TICKS);
        for vote in votes {
            let allowed = self
                .manifest
                .replica_with(&vote.replica)
                .is_some_and(|replica| replica.shard == vote.shard)
                && vote.components.batches.len() == self.manifest.shards() as usize
                && vote.tick >= oldest
                && vote.is_genuine(self.manifest.network);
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
        question
            .from
            .and_then(|key| self.manifest.replica_with(&key))
            .map_or_else(|| "?".to_string(), |replica| replica.name.clone())
    }

    fn status(&self, state: &State) -> Value {
        json!({
            "manifest": self.manifest_hash,
            "name": self.own.name,
            "shard": self.own.shard,
            "tick": state.completed,
            "end": state.end,
            "state": state.phase,
        })
    }

    /// Answers one request of the monitor on this machine (`live.rs`). Nothing here changes
    /// the run: the one thing a request leaves behind is the wish for a view.
    fn live(&self, request: &str, edges: &[u8], about: &About) -> Reply {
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
                let peers = self.manifest.peers_of(&self.own.name);
                let rows: Vec<PeerRow<'_>> = peers
                    .iter()
                    .map(|peer| PeerRow {
                        name: &peer.name,
                        address: &peer.address,
                    })
                    .collect();
                Reply::json(200, &self.state().traffic.page(&rows, traffic::now_ms()))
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
                // Edges never change in a run.
                if section == Section::Edges {
                    return Reply::bytes(edges[range].to_vec());
                }
                match self.view() {
                    Some(view) if section == Section::Nodes => {
                        Reply::bytes(view.nodes[range].to_vec())
                    }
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
        if query.split('&').any(|pair| pair == "section=nodes") {
            piece(&snapshot.nodes, offset, length)
        } else if query.split('&').any(|pair| pair == "section=inboxes") {
            piece(&snapshot.inboxes, offset, length)
        } else {
            error_answer(400, "a section is nodes or inboxes")
        }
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

/// The two hashes a result's digest words give: of the node blocks and of the inbox blocks.
fn word_hashes(nodes: &[u32], inboxes: &[u32]) -> (digest::Hash, digest::Hash) {
    (
        digest::sha256(&[bytemuck::cast_slice(nodes)]),
        digest::sha256(&[bytemuck::cast_slice(inboxes)]),
    )
}

/// This replica's side of the questions: who is asked, who is left alone for a while, and what
/// came of it.
struct Client<'a> {
    shared: &'a Shared,
    link: &'a Link,
    /// Replicas that didn't answer, and since when.
    down: HashMap<String, Instant>,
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

    /// Asks `peer`; `None` if it didn't answer, now or a moment ago.
    fn ask(&mut self, peer: &str, kind: Kind, url: &str) -> Option<Answer> {
        if self.is_down(peer) {
            return None;
        }
        let answer = self.link.ask(peer, url);
        self.count(peer, kind, 0, answer)
    }

    fn send(&mut self, peer: &str, kind: Kind, url: &str, body: &[u8]) -> Option<Answer> {
        if self.is_down(peer) {
            return None;
        }
        let answer = self.link.send(peer, url, body);
        self.count(peer, kind, body.len(), answer)
    }

    /// The names of every other replica: first those of `shard`, then the rest, who may pass
    /// on what they hold.
    fn peers_for(&self, shard: u32) -> Vec<String> {
        let own = &self.shared.own.name;
        let others = self
            .shared
            .manifest
            .replicas
            .iter()
            .filter(|r| r.name != *own);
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
                .manifest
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
            .committed(shard, tick, self.shared.manifest.quorum(shard))
        {
            Ok(vote) => Ok(vote.cloned()),
            Err(evidence) => Err(evidence.describe().into()),
        }
    }

    /// Downloads `total` bytes from `peer` in pieces; `url` is the question without offset and
    /// length. `None` if the peer doesn't give all of it.
    fn download(&mut self, peer: &str, kind: Kind, url: &str, total: usize) -> Option<Vec<u8>> {
        let mut bytes: Vec<u8> = Vec::with_capacity(total);
        while bytes.len() < total {
            let length = (total - bytes.len()).min(PIECE_BYTES);
            let question = format!("{url}&offset={}&length={length}", bytes.len());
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
                eprintln!(
                    "replica {peer} gave a batch of tick {tick} that isn't the committed one: \
                     left out"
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

    /// Takes the result of a tick of this replica's shard, `from` or later, from a replica of
    /// its group that holds one, and checks it against the committed votes: the tick, the node
    /// records after it and what the shard's own edges sent in it. `None` if no replica that
    /// answers holds a committed result yet; asking makes them keep the next one.
    fn fetch_result(&mut self, from: u64) -> gpu::Result<Option<Snapshot>> {
        let shard = self.shared.own.shard;
        let shape = self.shared.shape;
        for peer in self.peers_for(shard) {
            if self.shared.manifest.replica_named(&peer).map(|r| r.shard) != Some(shard) {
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
            let Some(vote) = self.committed(shard, tick)? else {
                continue;
            };
            let url = format!("/replica/state?tick={tick}&section=");
            let nodes_len = run::to_usize(shape.node_section_bytes());
            let inbox_len = run::to_usize(shape.inbox_section_bytes());
            let Some(nodes) = self.download(&peer, Kind::State, &format!("{url}nodes"), nodes_len)
            else {
                continue;
            };
            let Some(inboxes) =
                self.download(&peer, Kind::State, &format!("{url}inboxes"), inbox_len)
            else {
                continue;
            };
            let hashes = word_hashes(
                &digest::node_words(&nodes),
                &digest::inbox_words(&inboxes, shape.channels),
            );
            if hashes != (vote.components.nodes, vote.components.inboxes) {
                eprintln!(
                    "replica {peer} gave a result of tick {tick} that isn't the committed one: \
                     left out"
                );
                continue;
            }
            return Ok(Some(Snapshot {
                tick,
                nodes,
                inboxes,
            }));
        }
        Ok(None)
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
    edges: &'a [u8],
    ranges: Vec<Range<u64>>,
    /// One queue per other replica, emptied by a thread of its own: a replica that can't be
    /// reached delays nobody else's votes.
    senders: Vec<Sender<Arc<Vec<u8>>>>,
    /// The tick whose result is on the GPU and in `nodes`, not yet mixed with what other
    /// shards sent.
    result: Option<u64>,
    stop_requested: bool,
    delay: Option<Duration>,
    lie_from: Option<u64>,
    /// The tick count the file holds.
    written: u64,
    low_disk: bool,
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

    fn path(&self) -> String {
        self.file.path().display().to_string()
    }

    /// The error a run that can't go on ends with: `reason`, and where the file was left.
    fn stopped(&self, reason: &str) -> Box<dyn Error> {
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
        self.keep_snapshot(false)
    }

    /// Copies the result of the tick, while it is still apart from what other shards sent,
    /// for the replicas that ask for it. Only when one asked, or `always`.
    fn keep_snapshot(&mut self, always: bool) -> gpu::Result<()> {
        let Some(tick) = self.result else {
            return Ok(());
        };
        {
            let state = self.shared().state();
            let held = state
                .snapshot
                .as_ref()
                .is_some_and(|held| held.tick == tick);
            if held || !(state.snapshot_wanted || always) {
                return Ok(());
            }
        }
        if self.plan.chunk_count == 1 {
            self.processor.read_nodes(&mut self.nodes)?;
        }
        let mut inboxes = vec![0u8; run::to_usize(self.shared().shape.inbox_section_bytes())];
        self.processor.read_next_inboxes(&mut inboxes)?;
        let snapshot = Snapshot {
            tick,
            nodes: self.nodes.clone(),
            inboxes,
        };
        let mut state = self.shared().state();
        state.snapshot = Some(Arc::new(snapshot));
        state.snapshot_wanted = false;
        Ok(())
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
        if self.plan.chunk_count == 1 {
            self.processor.read_nodes(&mut self.nodes)?;
        }
        let mut inboxes = vec![0u8; run::to_usize(self.shared().shape.inbox_section_bytes())];
        self.processor.read_inboxes(&mut inboxes)?;
        let view = View {
            tick,
            nodes: self.nodes.clone(),
            inboxes,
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
        let quorum = self.shared().manifest.quorum(shard);
        let size = self.shared().manifest.group(shard).count();
        let started = Instant::now();
        let mut pulled = Instant::now();
        let mut reported = Instant::now();
        let mut pulls = 0u32;
        loop {
            self.check()?;
            if let Some(vote) = self.client.committed(shard, tick)? {
                return Ok(Awaited::Committed(Box::new(vote)));
            }
            let (possible, behind, votes) = {
                let state = self.shared().state();
                let later = state
                    .tally
                    .last_committed(own, self.shared().manifest.quorum(own));
                (
                    state.tally.can_commit(shard, tick, quorum, size),
                    later.is_some_and(|later| later > tick),
                    self.describe_votes(&state, shard, tick),
                )
            };
            if !possible {
                let reason = format!(
                    "tick {tick} of shard {shard} can't be committed: its {size} replica(s) \
                     voted and no {quorum} of them for the same result ({votes})"
                );
                return Err(self.fail(&reason));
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
        let votes: Vec<String> = state
            .tally
            .votes(shard, tick)
            .iter()
            .map(|vote| {
                let name = self
                    .shared()
                    .manifest
                    .replica_with(&vote.replica)
                    .map_or("?", |replica| replica.name.as_str());
                format!("{name} {}", &digest::hex(&vote.digest)[..12])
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

    /// Computes tick `tick` and votes for the result. `false` if the tick was committed by
    /// others while it ran here, and the work was dropped.
    fn compute(&mut self, tick: u64) -> gpu::Result<bool> {
        self.set_phase("computing");
        if let Some(delay) = self.delay {
            thread::sleep(delay);
        }
        let shape = self.shared().shape;
        if self.plan.chunk_count == 1 {
            self.processor.run_tick()?;
        } else {
            for chunk in self.plan.chunks(shape) {
                let bytes = ChunkBytes::new(shape, &chunk);
                self.processor.tick_chunk(
                    chunk.start,
                    &mut self.nodes[run::to_usize_range(&bytes.nodes)],
                    &self.edges[run::to_usize_range(&bytes.edges)],
                )?;
                // "Stop": a tick someone else's result already stands for isn't finished here.
                if self.committed_elsewhere(tick)? {
                    drop(self.processor.take_sent());
                    return Ok(false);
                }
            }
        }
        let own = self.shared().own.shard;
        let sent = self.processor.take_sent();
        let batches = batches_of(&sent, &self.ranges)?;
        let words = self.processor.seal()?;
        let (node_words, inbox_words) = words.split_at(words.len() / 2);
        let (mut nodes, inboxes) = word_hashes(node_words, inbox_words);
        if self.lie_from.is_some_and(|from| tick >= from) {
            nodes[0] ^= 1;
        }
        let components = Components {
            batches: batches.iter().map(|batch| Batch::of(batch)).collect(),
            nodes,
            inboxes,
        };
        let vote = Vote::sign(self.identity, shape.network, own, tick, components)?;
        let encoded = Arc::new(vote.encode());
        {
            let mut state = self.shared().state();
            state.signals_out += sent.len() as u64;
            for (to, batch) in (0u32..).zip(batches) {
                if to != own {
                    state.batches.insert((tick, own, to), Arc::new(batch));
                }
            }
            if let Err(evidence) = state.tally.add(vote) {
                state.evidence.get_or_insert(evidence);
            }
        }
        for sender in &self.senders {
            // A queue whose thread is gone has nobody to send to any more.
            let _ = sender.send(Arc::clone(&encoded));
        }
        self.result = Some(tick);
        Ok(true)
    }

    /// Takes the result of tick `from` or a later one from the replica's group in place of
    /// computing it, and returns the tick it is of.
    fn catch_up(&mut self, from: u64) -> gpu::Result<u64> {
        self.set_phase("catching up");
        self.result = None;
        let started = Instant::now();
        loop {
            self.check()?;
            if self.interrupt.is_set() && !self.stop_requested {
                self.request_stop();
            }
            if let Some(snapshot) = self.client.fetch_result(from)? {
                self.nodes = snapshot.nodes;
                if self.plan.chunk_count == 1 {
                    self.processor.upload(0, &self.nodes, self.edges)?;
                }
                self.processor.set_next_inboxes(&snapshot.inboxes)?;
                self.processor.set_tick(snapshot.tick);
                drop(self.processor.take_sent());
                self.result = Some(snapshot.tick);
                self.shared().state().taken += 1;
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

    /// The barrier of tick `tick`, whose result of this shard is in place: waits for the tick
    /// of every other shard to be committed, takes what they sent, and ends the tick. `false`
    /// if the network went on without this replica and what it needs is gone.
    fn barrier(&mut self, tick: u64) -> gpu::Result<bool> {
        self.set_phase("at the barrier");
        let own = self.shared().own.shard;
        let mut incoming: Vec<Arc<Vec<u8>>> = Vec::new();
        for shard in (0..self.shared().manifest.shards()).filter(|&shard| shard != own) {
            let vote = match self.await_commit(shard, tick)? {
                Awaited::Committed(vote) => vote,
                Awaited::Behind => return Ok(false),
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
                        .last_committed(own, self.shared().manifest.quorum(own))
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
        let alone = self.shared().manifest.group(own).count() == 1;
        self.keep_snapshot(last && !alone)?;
        let mut signals = 0u64;
        for batch in incoming {
            let records = records_of(&batch).ok_or("a committed batch isn't whole records")?;
            signals += records.len() as u64;
            self.processor.deliver(&records)?;
        }
        self.result = None;
        self.processor.end_tick()?;
        self.shared().state().signals_in += signals;
        Ok(true)
    }

    /// One tick, from wherever this replica is to the end of a barrier.
    fn tick(&mut self) -> gpu::Result<()> {
        let own = self.shared().own.shard;
        let mut tick = self.processor.tick();
        // A tick that is already committed is not computed again.
        let mut in_place = !self.committed_elsewhere(tick)? && self.compute(tick)?;
        if in_place {
            self.set_phase("waiting for a quorum");
            match self.await_commit(own, tick)? {
                Awaited::Committed(vote) => {
                    let mine = {
                        let state = self.shared().state();
                        let key = self.identity.public_key();
                        let votes = state.tally.votes(own, tick);
                        votes.iter().find(|v| v.replica == key).map(|v| v.digest)
                    };
                    if mine != Some(vote.digest) {
                        eprintln!(
                            "WARNING: this replica's result of tick {tick} is not the committed \
                             one: taking the committed result from its group"
                        );
                        in_place = false;
                    }
                }
                Awaited::Behind => in_place = false,
            }
        }
        loop {
            if !in_place {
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
    /// with the status flag set first and cleared after the sync.
    fn write_file(&mut self) -> gpu::Result<()> {
        self.set_phase("writing its file");
        let shape = self.shared().shape;
        if self.plan.chunk_count == 1 {
            self.processor.read_nodes(&mut self.nodes)?;
        }
        let mut inboxes = vec![0u8; run::to_usize(shape.inbox_section_bytes())];
        self.processor.read_inboxes(&mut inboxes)?;
        let tick = self.processor.tick();
        write_state(&mut self.file, self.interrupt, &self.nodes, &inboxes, tick)?;
        self.written = tick;
        Ok(())
    }

    /// Runs ticks until the end the replicas agreed on, or the tick a Ctrl-C stopped them at.
    fn ticks(&mut self) -> gpu::Result<()> {
        let checkpoint = self.shared().manifest.checkpoint;
        loop {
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
                state.in_tick = true;
            }
            self.tick()?;
            let completed = self.processor.tick();
            {
                let mut state = self.shared().state();
                state.completed = completed;
                state.in_tick = false;
                let oldest = completed.saturating_sub(KEEP_TICKS);
                state.tally.forget_before(oldest);
                state.batches = state.batches.split_off(&(oldest, 0, 0));
                if state
                    .snapshot
                    .as_ref()
                    .is_some_and(|held| held.tick < oldest)
                {
                    state.snapshot = None;
                }
            }
            if checkpoint > 0 && completed.is_multiple_of(checkpoint) {
                self.write_file()?;
            }
        }
    }

    /// Waits for the other replicas to tell where they are, until every shard has a quorum of
    /// replicas at the same tick, and sets the tick count the run ends at.
    fn start(&mut self, ticks: u64) -> gpu::Result<()> {
        let mine = self.processor.tick();
        let manifest = &self.client.shared.manifest;
        let peers = self.client.peers_for(self.client.shared.own.shard);
        let mut reported = Instant::now();
        let started = Instant::now();
        let grace = hook(START_GRACE_MS)?.map_or(START_GRACE, Duration::from_millis);
        loop {
            if self.interrupt.is_set() {
                return Err(format!("interrupted: {} unchanged", self.path()).into());
            }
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
                if status["manifest"].as_str() != Some(&self.client.shared.manifest_hash) {
                    return Err(format!(
                        "replica {peer} runs with another manifest: every replica of a run \
                         needs the same one"
                    )
                    .into());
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
                None if missing.is_empty() && (absent.is_empty() || started.elapsed() > grace) => {
                    if !absent.is_empty() {
                        println!(
                            "starting without replica(s) {}: they join when they are up",
                            absent.join(", ")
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
                    println!("joining a run that is under way, until tick {end}");
                } else {
                    println!(
                        "every shard has its quorum at tick {first}: running until tick {end}"
                    );
                }
                self.client.shared.state().end = Some(end);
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

/// Writes `nodes`, `inboxes` and `tick` over `file`: the status flag is set to "being written"
/// and synced first, and cleared only after the final sync.
fn write_state(
    file: &mut GraphFile,
    interrupt: &Interrupt,
    nodes: &[u8],
    inboxes: &[u8],
    tick: u64,
) -> gpu::Result<()> {
    let shown = file.path().display().to_string();
    interrupt.note_existing_file(file.path());
    interrupt.start_overwrite(|| file.set_status(Status::Writing))?;
    let corrupted = |err: Box<dyn Error>| format!("{err}; {shown} is corrupted");
    let mut write = || -> gpu::Result<()> {
        for (section, bytes) in [(Section::Nodes, nodes), (Section::Inboxes, inboxes)] {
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

/// Reads the manifest and the key, and finds this replica in the manifest by its key.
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
    link: &'scope Link,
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
            // A caller without a listed key, or one that went away, is not an error of ours.
            let _ = answer(stream, link, shared);
            *open.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        });
    }
}

fn answer(stream: TcpStream, link: &Link, shared: &Shared) -> io::Result<()> {
    // The listener doesn't block, and on some systems an accepted socket inherits that.
    stream.set_nonblocking(false)?;
    link.answer_question(stream, |question| shared.respond(&question))
}

/// Sends the votes queued for `peer` until the queue is closed.
fn push_votes(peer: &str, queue: &Receiver<Arc<Vec<u8>>>, link: &Link, shared: &Shared) {
    for votes in queue {
        if link.send(peer, "/replica/vote", &votes).is_ok() {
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
    if plan.tier == Tier::File {
        return Err(format!(
            "{shown} doesn't fit the RAM budget ({}): a replica holds its shard in RAM. Raise \
             --ram-budget, or split the network into more shards",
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
    let mut nodes = vec![0u8; run::to_usize(shape.node_section_bytes())];
    let mut edges = vec![0u8; run::to_usize(shape.edge_section_bytes())];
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
        || run::load_sections(&file, &plan, &mut nodes, &mut edges, &interrupt)?
            != Outcome::Finished
    {
        return Err(format!("interrupted: {shown} unchanged").into());
    }
    processor.set_inboxes(&inboxes)?;
    drop(inboxes);
    if plan.chunk_count == 1 {
        processor.upload(0, &nodes, &edges)?;
    }
    eprintln!(
        "WARNING: {shown} is overwritten in place when the run ends{}. Interrupting a write \
         (crash, power loss, a second Ctrl-C) leaves it corrupted; spikke sync repairs it from \
         the other replicas of its shard.{}",
        if manifest.checkpoint > 0 {
            format!(" and every {} ticks", manifest.checkpoint)
        } else {
            String::new()
        },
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
    let edges: &[u8] = &edges;
    let shared = Shared::new(manifest, own, shape, first_tick);
    let stop = AtomicBool::new(false);
    let open = Mutex::new(0usize);
    let start = Instant::now();
    let peers = shared.manifest.peers_of(&shared.own.name);
    thread::scope(|scope| {
        let (shared, link, stop) = (&shared, &link, &stop);
        scope.spawn(|| accept(scope, &socket, link, shared, stop, &open));
        if let Some(live) = &live {
            let about = &about;
            scope.spawn(move || live.serve(stop, |request| shared.live(request, edges, about)));
        }
        let mut senders: Vec<Sender<Arc<Vec<u8>>>> = Vec::new();
        for peer in &peers {
            let (sender, queue) = mpsc::channel::<Arc<Vec<u8>>>();
            senders.push(sender);
            scope.spawn(move || push_votes(&peer.name, &queue, link, shared));
        }
        let mut run = ReplicaRun {
            client: Client {
                shared,
                link,
                down: HashMap::new(),
            },
            identity: &identity,
            interrupt: &interrupt,
            file,
            plan,
            processor,
            nodes,
            edges,
            ranges: shard_ranges(shape),
            senders,
            result: None,
            stop_requested: false,
            delay: None,
            lie_from: None,
            written: first_tick,
            low_disk,
        };
        let outcome = run_replica(&mut run, ticks, first_tick, start);
        // Closes the vote queues, which ends their threads, and the listener.
        drop(run);
        stop.store(true, Ordering::SeqCst);
        outcome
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
    let _ = run.low_disk;
    run.start(ticks)?;
    run.ticks()?;
    let last_tick = run.processor.tick();
    if run.written != last_tick {
        run.write_file()?;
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
         {first_tick}, {} result(s) taken from other replicas, {} signals sent to other shards \
         and {} taken from them, {} sent and {} received over the link (GPU time {})",
        run.path(),
        progress::human_duration(start.elapsed()),
        last_tick - first_tick,
        state.taken,
        state.signals_out,
        state.signals_in,
        progress::human_bytes(sent.bytes),
        progress::human_bytes(received.bytes),
        progress::human_duration(run.processor.gpu_time())
    );
    Ok(())
}

/// `spikke sync`: brings the shard file `path` to where the running replicas of its shard are,
/// without computing. Takes the result of their latest committed tick and what the other
/// shards sent in it, checks both against the committed votes, and writes the file.
pub fn sync(path: &Path, replica: &ReplicaOptions) -> gpu::Result<()> {
    let shown = path.display();
    let (manifest, identity, own) = load(replica)?;
    let mut file = GraphFile::open_for_repair(path)?;
    let shape = file.shape();
    check_shard(path, shape, &manifest, &own)?;
    let link = Link::try_new(&identity, manifest.peers_of(&own.name))?;
    let interrupt = Interrupt::install()?;
    let shared = Shared::new(manifest, own, shape, file.tick());
    let mut client = Client {
        shared: &shared,
        link: &link,
        down: HashMap::new(),
    };
    let own = shared.own.shard;
    println!(
        "{shown}: shard {} of network {:016x}, at tick {}; asking the replicas of its shard",
        shape.shard,
        shape.network,
        file.tick()
    );
    let started = Instant::now();
    let give_up = |what: &str| -> Box<dyn Error> {
        format!("{what}; {shown} unchanged. A sync needs a run of the shard's replicas under way")
            .into()
    };
    let (snapshot, batches) = 'found: loop {
        if interrupt.is_set() {
            return Err(format!("interrupted: {shown} unchanged").into());
        }
        if started.elapsed() > give_up_after() {
            return Err(give_up("no replica of the shard gave a committed result"));
        }
        thread::sleep(WAIT);
        let Some(snapshot) = client.fetch_result(0)? else {
            continue;
        };
        // What the other shards sent in that tick, each checked against its shard's commit.
        let mut batches: Vec<Arc<Vec<u8>>> = Vec::new();
        for shard in (0..shared.manifest.shards()).filter(|&shard| shard != own) {
            if client.committed(shard, snapshot.tick)?.is_none() {
                client.pull_votes(shard, snapshot.tick, true);
            }
            let Some(vote) = client.committed(shard, snapshot.tick)? else {
                continue 'found;
            };
            if vote.components.batches[own as usize].count == 0 {
                continue;
            }
            match client.fetch_batch(shard, snapshot.tick, &vote) {
                Some(batch) => batches.push(batch),
                None => continue 'found,
            }
        }
        break (snapshot, batches);
    };
    let mut inboxes = snapshot.inboxes;
    for batch in &batches {
        add_to_inboxes(&mut inboxes, shape.channels, batch);
    }
    let tick = snapshot.tick + 1;
    write_state(&mut file, &interrupt, &snapshot.nodes, &inboxes, tick)?;
    println!(
        "done: {shown} is at tick {tick}, as {} replica(s) of its shard voted",
        shared.manifest.quorum(own)
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::Dimensions;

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
