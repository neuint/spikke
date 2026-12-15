//! What happened in the run, for the monitor's page: events, and the history kept for after
//! the run.

use std::path::Path;
use std::time::Instant;

use serde_json::json;

use crate::commands::replica::shared::threads::Shared;
use crate::domain::events;
use crate::domain::traffic;
use crate::engine::live;

impl Shared {
    /// Prints `text`, a warning to stderr and anything else to stdout, and keeps it as an event
    /// for the monitor's page. Takes the state's lock: never call it while holding it.
    pub fn tell(&self, kind: events::Kind, text: &str) {
        if kind == events::Kind::Warning {
            eprintln!("{text}");
        } else {
            println!("{text}");
        }
        self.note(kind, text);
    }

    /// Takes up the traffic history and the events the last run of the file at `path` kept,
    /// when it was a run of this network.
    pub fn restore_history(&self, path: &Path) {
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
    pub fn keep_history(&self, path: &Path) {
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
    pub fn note(&self, kind: events::Kind, text: &str) {
        let mut state = self.state();
        let tick = state.completed;
        let text = text.strip_prefix("WARNING: ").unwrap_or(text);
        state.events.add(kind, tick, text.to_string());
    }
}
