//! Test-only environment hooks of a replica. Never set them in real runs.

use std::env;

use crate::platform::error;

/// Test-only hook: wait this many milliseconds before computing each tick, as a slow machine
/// would.
pub(super) const DELAY_MS: &str = "SPIKKE_TEST_REPLICA_DELAY_MS";

/// Test-only hook: vote for a result this replica didn't compute, from this tick on.
pub(super) const LIE_FROM_TICK: &str = "SPIKKE_TEST_REPLICA_LIE_FROM_TICK";

/// Test-only hook: a fault in this tick: one bit of the last node record this replica computed
/// is wrong, once.
pub(super) const FAULT_AT_TICK: &str = "SPIKKE_TEST_REPLICA_FAULT_AT_TICK";

/// Test-only hook: a fault in the lists of this tick: one bit of an entry's source is wrong, once,
/// from the start of the tick on, after the digest words of the lists are taken. The vote of the
/// next tick differs.
pub(super) const TARGET_FAULT_AT_TICK: &str = "SPIKKE_TEST_REPLICA_TARGET_FAULT_AT_TICK";

/// Test-only hook: the names of replicas, separated by commas, that this replica can't reach
/// directly, as if the network between them dropped everything.
pub(super) const UNREACHABLE: &str = "SPIKKE_TEST_REPLICA_UNREACHABLE";

/// Test-only hook: give up waiting for the other replicas after this many milliseconds, not
/// after [`GIVE_UP_AFTER`].
pub(super) const GIVE_UP_MS: &str = "SPIKKE_TEST_GIVE_UP_MS";

/// Test-only hook: wait this many milliseconds for the replicas that aren't up yet before a
/// run starts without them, not [`START_GRACE`].
pub(super) const START_GRACE_MS: &str = "SPIKKE_TEST_START_GRACE_MS";

/// Test-only hook: judge the balance of the run from this many ticks, not from
/// `balance::WINDOW`, so that a test of a few ticks hears what a run of hundreds would.
pub(super) const BALANCE_WINDOW: &str = "SPIKKE_TEST_BALANCE_WINDOW";

pub(super) fn hook(name: &str) -> error::Result<Option<u64>> {
    match env::var(name) {
        Ok(text) => text
            .parse()
            .map(Some)
            .map_err(|_| format!("{name} must be a number, got '{text}'").into()),
        Err(_) => Ok(None),
    }
}
