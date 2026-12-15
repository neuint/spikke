//! What a run shows of itself: the phase it is in, and a view of its records between two ticks.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::domain::events::Events;

/// For how long after a request for records the run keeps making views.
pub(super) const WANTED_FOR: Duration = Duration::from_secs(3);

/// The least time between two views.
pub(super) const EVERY: Duration = Duration::from_millis(500);

/// How long a request waits for a view made after it came.
pub(super) const WAIT_FOR: Duration = Duration::from_secs(2);

/// How often a waiting request looks again.
pub(super) const LOOK_EVERY: Duration = Duration::from_millis(20);

/// The records of a file between two ticks.
pub struct View {
    /// The tick count the records are at.
    pub tick: u64,
    /// The node section.
    pub nodes: Vec<u8>,
    /// The edge section.
    pub edges: Vec<u8>,
    /// The inbox section: what the nodes read in the next tick.
    pub inboxes: Vec<u8>,
    /// The output of every node in the tick before, if any tick ran.
    pub outputs: Option<Vec<u8>>,
}

/// What a run is doing, in the words the page knows (`page_state` in `commands/replica`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Loading its file.
    Starting,
    /// Running ticks.
    Computing,
    /// Writing its file.
    Writing,
}

pub(super) struct State {
    pub(super) tick: u64,
    pub(super) phase: Phase,
    pub(super) view: Option<Arc<View>>,
    /// When the run last found `view` to be the state it is at.
    pub(super) checked: Option<Instant>,
    /// When the monitor last asked for records.
    pub(super) wanted: Option<Instant>,
    /// What happened in the run, for the monitor's page.
    pub(super) events: Events,
}
