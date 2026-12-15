//! `Watch`: what a run of one process keeps for the monitor, tick by tick.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use serde_json::json;

use crate::domain::events::{self, Events};
use crate::domain::format::Shape;
use crate::domain::plan::Tier;
use crate::domain::traffic::{self, Traffic};
use crate::engine::live::{self, Listener};
use crate::engine::watch::view::{EVERY, Phase, State, View, WANTED_FOR};
use crate::platform::error;

/// The side of a run that the monitor asks.
pub struct Watch {
    state: Mutex<State>,
    pub(super) changed: Condvar,
    pub(super) shape: Shape,
    pub(super) tier: Tier,
    pub(super) adapter: String,
    /// The tick count the run ends at.
    pub(super) end: u64,
    /// `None` if the socket couldn't be opened: the run goes on unseen.
    pub(super) listener: Option<Listener>,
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

    pub(super) fn state(&self) -> MutexGuard<'_, State> {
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

    /// Between two ticks, at tick count `tick`: has `copy` make a view if the monitor asked for
    /// records a moment ago and the last view is of another tick and not too recent.
    pub fn between_ticks(
        &self,
        tick: u64,
        copy: impl FnOnce() -> error::Result<View>,
    ) -> error::Result<()> {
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
}
