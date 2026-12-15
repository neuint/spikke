//! The loop: ticks until the end the replicas agreed on, or the tick a stop made the last.

use std::sync::PoisonError;

use crate::commands::replica::main_thread::replica_run::{ReplicaRun, Stop};
use crate::commands::replica::timing::{HOLD_FOR, KEEP_TICKS, WAIT};
use crate::domain::events;
use crate::platform::error;

impl ReplicaRun<'_> {
    /// Runs ticks until the end the replicas agreed on, or the tick a stop (a Ctrl-C, or lists
    /// that outgrew their room) made every replica's last.
    pub fn ticks(&mut self) -> error::Result<()> {
        loop {
            let checkpoint = self.shared().manifest().checkpoint;
            self.check()?;
            if self.interrupt.is_set() && !self.stop_requested {
                self.request_stop(Stop::CtrlC);
            }
            self.keep_view()?;
            let tick = self.processor.tick();
            let last = {
                let state = self.shared().state();
                state.end.into_iter().chain(state.stop_at).min()
            };
            if last.is_some_and(|last| tick >= last) {
                return Ok(());
            }
            // The lists outgrew their room at the last barrier, or with a result taken: no run of
            // this replica's may go on with them. Every replica stops at the same tick, as for a
            // Ctrl-C, so the files of the network stay at one tick: a replica that left alone
            // would leave the other shards waiting for its votes, at another tick than its file.
            if self.outgrown.is_some() && self.outgrown_at.is_none() {
                self.outgrown_at = Some(tick);
                // Unless this replica is behind: it computed the tick as from the log, and another
                // has completed more ticks, so its group committed them without it and goes on
                // without it. A stop from here would be at that replica's tick, every tick up to
                // it read past the room, and the room is this replica's own: one that started from
                // an older file has less. It leaves alone, as any replica may, and catches up when
                // run again. One that is only part of a tick behind (a quorum without it) stops
                // every replica, as one at the front does, which asks nobody first.
                if self.replaying && self.furthest_peer() > tick {
                    let text = format!(
                        "the lists grew past the room this run planned for them at tick {tick}, \
                         behind the others: leaving the run there"
                    );
                    self.shared().tell(events::Kind::Warning, &text);
                    return Ok(());
                }
                let text = format!(
                    "the lists grew past the room this run planned for them at tick {tick}: \
                     stopping every replica"
                );
                self.shared().tell(events::Kind::Warning, &text);
                if !self.is_stopping() {
                    self.request_stop(Stop::Outgrown);
                }
                continue;
            }
            {
                let mut state = self.shared().state();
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
}
