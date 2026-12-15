//! Ending a run: an error that stops everyone, and the stop every replica makes at the same
//! tick after a Ctrl-C or lists that outgrew their room.

use std::error::Error;
use std::time::Instant;

use serde_json::Value;

use crate::commands::replica::main_thread::replica_run::{ReplicaRun, Stop};
use crate::commands::replica::timing::KEEP_HISTORY_EVERY;
use crate::domain::events;
use crate::domain::traffic::Kind;
use crate::platform::error;

impl ReplicaRun<'_> {
    /// The error a run that can't go on ends with: `reason`, and where the file was left.
    pub(super) fn stopped(&self, reason: &str) -> Box<dyn Error> {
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
    pub(super) fn check(&mut self) -> error::Result<()> {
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
    pub(super) fn fail(&mut self, reason: &str) -> Box<dyn Error> {
        self.client.abort_all(reason);
        self.stopped(reason)
    }

    /// What a waiting replica does between looks: starts the stop on Ctrl-C, and keeps the
    /// result of the tick for replicas that asked for it.
    pub(super) fn housekeeping(&mut self) -> error::Result<()> {
        if self.interrupt.is_set() && !self.stop_requested {
            self.request_stop(Stop::CtrlC);
        }
        let kept_at = self.shared().state().kept_at;
        if kept_at.is_none_or(|at| at.elapsed() > KEEP_HISTORY_EVERY) {
            self.shared().keep_history(self.file.path());
        }
        self.keep_snapshot(false)
    }

    /// Ctrl-C, or lists that outgrew their room (`why`): asks every replica to hold, takes the
    /// furthest tick any of them is in, and makes that the tick everyone stops at, so the files
    /// of a network end at the same tick. No replica passes the barrier of a tick without every
    /// shard's result of it, so that is at most one tick past this replica's: lists that outgrew
    /// stop the run only from a replica that isn't behind (see `ticks`).
    pub(super) fn request_stop(&mut self, why: Stop) {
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
        let own = self.shared().own.shard;
        let (stopping, outgrown) = match why {
            Stop::CtrlC => (
                format!("a Ctrl-C here: every replica stops after tick {last}"),
                String::new(),
            ),
            Stop::Outgrown => (
                format!(
                    "the lists of shard {own} outgrew their room: every replica stops after tick \
                     {last}"
                ),
                format!("&outgrown={own}"),
            ),
        };
        self.shared().note(events::Kind::Run, &stopping);
        for peer in &peers {
            let url = format!("/replica/stop?tick={last}{outgrown}");
            self.client.send(peer, Kind::Control, &url, b"");
        }
        let mut state = self.shared().state();
        state.stop_at = Some(state.stop_at.map_or(last, |at| at.max(last)));
        if why == Stop::Outgrown {
            state.outgrew.get_or_insert(own);
        }
        state.hold = None;
    }

    /// The most ticks any other replica of the run says it has completed (`/replica/status`); 0
    /// when none answers. Asked only when lists outgrew their room, to know whether this replica
    /// is behind the others.
    pub(super) fn furthest_peer(&mut self) -> u64 {
        let peers = self.client.peers_for(self.shared().own.shard);
        let mut furthest: u64 = 0;
        for peer in &peers {
            let tick = self
                .client
                .ask(peer, Kind::Status, "/replica/status")
                .and_then(|answer| serde_json::from_slice::<Value>(&answer.body).ok())
                .and_then(|status| status["tick"].as_u64());
            furthest = furthest.max(tick.unwrap_or(0));
        }
        furthest
    }

    /// Whether the run is being stopped (here or by another replica).
    pub(super) fn is_stopping(&self) -> bool {
        self.stop_requested || self.shared().state().stop_at.is_some()
    }
}
