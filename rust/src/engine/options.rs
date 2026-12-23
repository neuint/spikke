//! What the user asked of a run, whatever the command: budgets, the adapter, the model, set-up
//! files, and what a run takes from outside and records.

use std::ops::Range;
use std::path::PathBuf;
use std::time::Duration;

/// Settings shared by the commands that run a job.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Options {
    /// Cap on host memory per chunk, in bytes (`--ram-budget`).
    pub ram_budget: Option<u64>,
    /// Cap on GPU memory per chunk, in bytes (`--gpu-budget`).
    pub gpu_budget: Option<u64>,
    /// Proceed in place even when free disk space is low (`--allow-low-disk`).
    pub allow_low_disk: bool,
    /// Part of the adapter line `spikke info` prints, to pick that adapter
    /// (`--adapter`); `None` picks the high-performance adapter.
    pub adapter: Option<String>,
    /// The model's WESL file (`--model`); `None` is the built-in model.
    pub model: Option<PathBuf>,
    /// Set-up files (`--setup`, any number), in the order they are applied to a new file.
    pub setups: Vec<PathBuf>,
    /// Signals from outside, added while ticks run (`--input`).
    pub input: Option<PathBuf>,
    /// Where the node records after every tick are appended (`--record`).
    pub record: Option<PathBuf>,
    /// Where the outputs of the nodes in every tick are appended (`--record-outputs`).
    pub record_outputs: Option<PathBuf>,
    /// The nodes that are recorded (`--record-nodes`); `None` is every node of the run.
    pub record_nodes: Option<Range<u64>>,
    /// How long a run waits before every tick (`--delay`, in milliseconds); `None` is what the
    /// network file says, and no wait without one.
    pub delay: Option<Duration>,
}
