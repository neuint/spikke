//! The balance of a run of replicas, judged by each replica from its own clock: whether its
//! shard holds the network back or waits for the others, whether it is slower than the other
//! replicas of its shard, and the shard sizes that would even the ticks. Advice only: nothing
//! here changes a run. Pure, like `plan`: times come in as numbers.
//!
//! Its modules:
//!
//! - `sample`: `Sample`, a tick as one replica saw it: when it voted, when the others' votes
//!   came, when each shard was committed.
//! - `window`: `Window`, the last ticks measured, and the typical (median) value of a measure.
//! - `findings`: `findings`, what holds for a replica at its `Place` in the run: a `Finding`
//!   for a shard that holds the network back, one that waits, a replica slower than its group.
//! - `sizes`: `suggested_sizes`, the network's neurons shared out by the shards' speeds.
//! - `telling`: `describe`, the text of a warning, and `Told`, which says whether a finding is
//!   news.

mod findings;
mod sample;
mod sizes;
mod telling;
#[cfg(test)]
mod testing;
mod window;

pub use findings::{Place, findings};
pub use sample::Sample;
pub use telling::{Told, describe};
pub use window::{WINDOW, Window};
