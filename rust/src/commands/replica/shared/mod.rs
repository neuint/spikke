//! What every thread of a replica knows: who takes part in the run, and the state the main
//! thread and the threads that answer share behind one lock.
//!
//! Its modules:
//!
//! - `threads`: `Shared`, what every thread holds a reference to.
//! - `state`: `State`, what is behind the lock, with the result and the view kept for others.
//! - `members`: the manifest that holds for each tick, and the link.
//! - `seen`: `Seen`, when the votes of a tick came and when each shard's tick was committed
//!   here: what the balance of the run is measured from.
//! - `history`: events, and the history kept for after the run.

mod history;
mod members;
mod seen;
mod state;
mod threads;

pub use members::Members;
pub use state::{About, Snapshot, State, View};
pub use threads::Shared;
