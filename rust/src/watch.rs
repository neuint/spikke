//! What a run of one process shows the monitor of its machine while it runs: where it is, and
//! its records between two ticks. It answers on the socket of its file (`live.rs`), with the
//! requests a replica answers (`Shared::live` in `replica.rs`).
//!
//! Every request reads. A view of the records is a copy the run makes between two ticks, and
//! only while the monitor asks, so the monitor never sees half a tick and costs a run that
//! nobody looks at nothing. A run in the `file` tier makes none: its records are in the file,
//! which is whole only between two ticks.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;

use crate::chunk_processor::OUTPUT_BYTES;
use crate::events::{self, Events};
use crate::format::Shape;
use crate::gpu;
use crate::graph_file::Section;
use crate::live::{self, Listener, Reply};
use crate::monitor;
use crate::plan::Tier;
use crate::traffic::{self, Traffic};

/// For how long after a request for records the run keeps making views.
const WANTED_FOR: Duration = Duration::from_secs(3);
/// The least time between two views.
const EVERY: Duration = Duration::from_millis(500);
/// How long a request waits for a view made after it came.
const WAIT_FOR: Duration = Duration::from_secs(2);
/// How often a waiting request looks again.
const LOOK_EVERY: Duration = Duration::from_millis(20);

/// The records of a file between two ticks.
pub struct View {
    /// The tick count the records are at.
    pub tick: u64,
    /// The node section.
    pub nodes: Vec<u8>,
    /// The edge section, when the model learns: otherwise no tick changes it, and the run
    /// shares the one it holds (see [`Watch::set_edges`]).
    pub edges: Option<Vec<u8>>,
    /// The inbox section: what the nodes read in the next tick.
    pub inboxes: Vec<u8>,
    /// The output of every node in the tick before, if any tick ran.
    pub outputs: Option<Vec<u8>>,
}

/// What a run is doing, in the words the page knows (`page_state` in `replica.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Loading its file.
    Starting,
    /// Running ticks.
    Computing,
    /// Writing its file.
    Writing,
}

struct State {
    tick: u64,
    phase: Phase,
    view: Option<Arc<View>>,
    /// When the run last found `view` to be the state it is at.
    checked: Option<Instant>,
    /// When the monitor last asked for records.
    wanted: Option<Instant>,
    /// The edge section, which no tick changes, while the run holds it in memory.
    edges: Option<Arc<Vec<u8>>>,
    /// What happened in the run, for the monitor's page.
    events: Events,
}

/// The side of a run that the monitor asks.
pub struct Watch {
    state: Mutex<State>,
    changed: Condvar,
    shape: Shape,
    tier: Tier,
    adapter: String,
    /// The tick count the run ends at.
    end: u64,
    /// `None` if the socket couldn't be opened: the run goes on unseen.
    listener: Option<Listener>,
    /// The file the run holds: its events are kept under its name for after the run.
    path: PathBuf,
}

impl Watch {
    /// Opens the socket of the file at `path`, of `shape`, which the caller holds the lock of.
    /// The run is at tick count `tick` and ends at `end`. A socket that can't be opened is a
    /// warning: the monitor is a convenience.
    pub fn open(
        path: &Path,
        shape: Shape,
        tier: Tier,
        adapter: String,
        tick: u64,
        end: u64,
    ) -> Watch {
        let listener = match Listener::open(path) {
            Ok(listener) => Some(listener),
            Err(err) => {
                eprintln!("WARNING: the monitor can't show this run while it goes on: {err}");
                None
            }
        };
        let mut events = Events::default();
        // The events of the run before, if it was a run of this network, come first.
        if let Some(kept) = live::take_up(path, &shape)
            && kept["network"].as_str() == Some(&format!("{:016x}", shape.network))
        {
            events.restore(&kept["events"]);
        }
        let started =
            format!("the run started at tick {tick}, in the {tier} tier: until tick {end}");
        events.add(events::Kind::Run, tick, started);
        Watch {
            state: Mutex::new(State {
                tick,
                phase: Phase::Starting,
                view: None,
                checked: None,
                wanted: None,
                edges: None,
                events,
            }),
            changed: Condvar::new(),
            shape,
            tier,
            adapter,
            end,
            listener,
            path: path.to_path_buf(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // Every change is a single assignment: a panic leaves nothing half-changed.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Says where the run is.
    pub fn at(&self, tick: u64, phase: Phase) {
        let mut state = self.state();
        if phase != state.phase {
            let text = match phase {
                Phase::Starting => format!("starting at tick {tick}"),
                Phase::Computing => format!("computing from tick {tick}"),
                Phase::Writing => format!("writing the file at tick {tick}"),
            };
            state.events.add(events::Kind::Run, tick, text);
            // Kept for the monitor to show after the run, and for the next run to go on
            // from. Best effort: the monitor is a convenience.
            let kept = json!({
                "network": format!("{:016x}", self.shape.network),
                "traffic": Traffic::default().history(traffic::now_ms()),
                "events": state.events.page(0),
            });
            let _ = live::keep(&self.path, &self.shape, &kept);
        }
        state.tick = tick;
        state.phase = phase;
    }

    /// Gives the monitor the edge section for as long as the run holds it, or takes it back.
    pub fn set_edges(&self, edges: Option<Arc<Vec<u8>>>) {
        self.state().edges = edges;
    }

    /// Between two ticks, at tick count `tick`: has `copy` make a view if the monitor asked for
    /// records a moment ago and the last view is of another tick and not too recent.
    pub fn between_ticks(
        &self,
        tick: u64,
        copy: impl FnOnce() -> gpu::Result<View>,
    ) -> gpu::Result<()> {
        {
            let mut state = self.state();
            state.tick = tick;
            let wanted = state.wanted.is_some_and(|at| at.elapsed() < WANTED_FOR);
            if !wanted {
                state.view = None;
                state.checked = None;
                return Ok(());
            }
            let current = state.view.as_ref().is_some_and(|view| view.tick == tick);
            let recent = state.checked.is_some_and(|at| at.elapsed() < EVERY);
            if current {
                state.checked = Some(Instant::now());
            }
            if current || (recent && state.view.is_some()) {
                drop(state);
                self.changed.notify_all();
                return Ok(());
            }
        }
        let view = copy()?;
        let mut state = self.state();
        state.view = Some(Arc::new(view));
        state.checked = Some(Instant::now());
        drop(state);
        self.changed.notify_all();
        Ok(())
    }

    /// Whether a view would be made now: the run keeps the outputs of a tick only then.
    #[must_use]
    pub fn is_watched(&self) -> bool {
        self.state()
            .wanted
            .is_some_and(|at| at.elapsed() < WANTED_FOR)
    }

    /// The view for a request: one made or confirmed after the request came, or if the run is
    /// inside a longer tick, the last one.
    fn view(&self) -> Option<Arc<View>> {
        let asked = Instant::now();
        let mut state = self.state();
        loop {
            state.wanted = Some(Instant::now());
            let fresh = state.checked.is_some_and(|checked| checked >= asked);
            if fresh || asked.elapsed() > WAIT_FOR {
                return state.view.clone();
            }
            state = self
                .changed
                .wait_timeout(state, LOOK_EVERY)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Answers one request of the monitor.
    fn answer(&self, request: &str) -> Reply {
        let words: Vec<&str> = request.split(' ').collect();
        match words.as_slice() {
            ["status"] => {
                let state = self.state();
                let shape = self.shape;
                let phase = match state.phase {
                    Phase::Starting => "starting",
                    Phase::Computing => "computing",
                    Phase::Writing => "writing",
                };
                Reply::json(
                    200,
                    &json!({
                        "replica": null,
                        "network": format!("{:016x}", shape.network),
                        "shard": shape.shard.index(),
                        "shardCount": shape.shard.count(),
                        "firstNode": shape.first_node,
                        "nodeCount": shape.nodes,
                        "sizes": shape.dimensions.used_sizes(),
                        "edgesPerNode": shape.edges_per_node,
                        "channels": shape.channels,
                        "tier": self.tier.to_string(),
                        "adapter": self.adapter,
                        "tick": state.tick,
                        "end": self.end,
                        "state": phase,
                    }),
                )
            }
            // A run of one process talks to nobody.
            ["traffic"] => Reply::json(200, &Traffic::default().page(&[], traffic::now_ms())),
            ["traffic", "history"] => {
                Reply::json(200, &Traffic::default().history(traffic::now_ms()))
            }
            ["events", after] => match after.parse::<u64>() {
                Ok(after) => Reply::json(200, &self.state().events.page(after)),
                Err(_) => Reply::error(400, "after must be a whole number"),
            },
            ["bytes", section, first, count] => {
                let (Ok(first), Ok(count)) = (first.parse::<u64>(), count.parse::<u64>()) else {
                    return Reply::error(400, "first and count must be whole numbers");
                };
                self.bytes(section, first, count)
            }
            _ => Reply::error(400, "no such request"),
        }
    }

    fn bytes(&self, section: &str, first: u64, count: u64) -> Reply {
        let shape = self.shape;
        let range = match section {
            "outputs" => {
                if count > monitor::MAX_BYTES_PER_REQUEST / OUTPUT_BYTES {
                    return Reply::error(400, "too many outputs for one request");
                }
                let first = first.min(shape.nodes);
                let end = first + count.min(shape.nodes - first);
                Ok(first * OUTPUT_BYTES..end * OUTPUT_BYTES)
            }
            "nodes" => monitor::byte_range(shape, Section::Nodes, first, count),
            "edges" => monitor::byte_range(shape, Section::Edges, first, count),
            "inboxes" => monitor::byte_range(shape, Section::Inboxes, first, count),
            _ => return Reply::error(400, "no such section"),
        };
        let range = match range {
            Ok(range) => range.start as usize..range.end as usize,
            Err(reason) => return Reply::error(400, &reason),
        };
        if self.tier == Tier::File {
            return Reply::error(
                409,
                "this run is in the file tier: its records are in the file, which can be read \
                 when the run has ended",
            );
        }
        if section == "edges"
            && let Some(edges) = self.state().edges.clone()
        {
            return Reply::bytes(edges[range].to_vec());
        }
        let Some(view) = self.view() else {
            return Reply::error(
                409,
                "the run is inside a tick: its records can be read between two ticks",
            );
        };
        match section {
            "nodes" => Reply::bytes(view.nodes[range].to_vec()),
            "edges" => match &view.edges {
                Some(edges) => Reply::bytes(edges[range].to_vec()),
                None => Reply::error(409, "the run is loading or writing its file"),
            },
            "inboxes" => Reply::bytes(view.inboxes[range].to_vec()),
            _ => match &view.outputs {
                Some(outputs) => Reply::bytes(outputs[range].to_vec()),
                None => Reply::error(404, "no outputs: no tick ran yet"),
            },
        }
    }
}

/// Runs `body` while the monitor's requests about `watches` are answered, each on a thread of
/// its own, and returns what `body` returns.
pub fn serving<T>(watches: &[&Watch], body: impl FnOnce() -> T) -> T {
    let stop = AtomicBool::new(false);
    thread::scope(|scope| {
        for watch in watches {
            if let Some(listener) = &watch.listener {
                let stop = &stop;
                scope.spawn(move || listener.serve(stop, |request| watch.answer(request)));
            }
        }
        let result = body();
        stop.store(true, Ordering::SeqCst);
        result
    })
}
