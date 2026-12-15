//! How long a replica waits, and how much it keeps for the others.

use std::time::Duration;

use crate::commands::replica::hooks::{self, GIVE_UP_MS};

/// Ticks whose votes and batches a replica keeps after it completed them, for replicas that
/// are behind.
pub(super) const KEEP_TICKS: u64 = 4;

/// How long a wait sleeps before it looks again.
pub(super) const WAIT: Duration = Duration::from_millis(20);

/// How often a replica that waits asks for votes that weren't pushed to it.
pub(super) const PULL_EVERY: Duration = Duration::from_millis(250);

/// How often a replica writes down its traffic history and events for after the run.
pub(super) const KEEP_HISTORY_EVERY: Duration = Duration::from_secs(30);

/// How long a replica that didn't answer is left alone.
pub(super) const DOWN_FOR: Duration = Duration::from_secs(1);

/// How often a replica that waits says what for.
pub(super) const REPORT_EVERY: Duration = Duration::from_secs(10);

/// How long a replica waits for what it needs for a tick before it checks whether its shard
/// went on without it.
pub(super) const STALE_AFTER: Duration = Duration::from_millis(500);

/// How long a replica that was asked to hold waits for the tick to stop at.
pub(super) const HOLD_FOR: Duration = Duration::from_secs(20);

/// How long a replica that must stop, or take a result from another, goes without progress
/// before it gives up.
const GIVE_UP_AFTER: Duration = Duration::from_secs(30);

/// How long a finished replica stays to serve the ones that aren't done.
pub(super) const LINGER_FOR: Duration = Duration::from_secs(3);

/// How long a run that has its quorums waits for the replicas that aren't up yet, so that
/// replicas started together also run together.
pub(super) const START_GRACE: Duration = Duration::from_secs(10);

/// For how long after the monitor's last request for records the replica keeps a view for it.
pub(super) const VIEW_WANTED_FOR: Duration = Duration::from_secs(3);

/// The least time between two views: a replica with fast ticks doesn't copy every one.
pub(super) const VIEW_EVERY: Duration = Duration::from_millis(500);

/// How long a request of the monitor waits for a view before it takes an older one.
pub(super) const VIEW_WAIT: Duration = Duration::from_secs(2);

/// How long a replica goes without progress before it gives up.
pub(super) fn give_up_after() -> Duration {
    match hooks::hook(GIVE_UP_MS) {
        Ok(Some(milliseconds)) => Duration::from_millis(milliseconds),
        _ => GIVE_UP_AFTER,
    }
}
