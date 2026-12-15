//! The run of one replica on its main thread: every tick computed, voted for, committed and
//! ended at a barrier, the file written, and the stop every replica makes together.
//!
//! In reading order:
//!
//! - `replica_run`: `ReplicaRun`, everything the main thread holds.
//! - `loaded`: what the run starts from: the shard as the command loaded it, and the queues
//!   of its votes.
//! - `start`: the start, when the replicas find where each other is, and the end, when one
//!   stays for the others.
//! - `ticks`: the loop, to the end agreed on or the tick a stop made the last.
//! - `tick`: one tick, from wherever the replica is to the end of a barrier.
//! - `compute`: computing a tick and voting for its result.
//! - `voting`: the vote for a computed tick: its batches, the digest signed, the vote cast.
//! - `commit`: waiting for a tick of a shard to be committed.
//! - `at_barrier`: the barrier: batches taken, signals delivered, edits applied, lists moved.
//! - `catch_up`: the committed result taken from the group in place of computing it.
//! - `lists`: the lists held: their hash for the vote, and those of a result taken.
//! - `keeping`: copies kept for others: the result of a tick, and the view for the monitor.
//! - `record`: the frames of `--record` and `--record-outputs`.
//! - `write_file`: the state written over the file.
//! - `manifests`: going on with another manifest (`<manifest>.next`).
//! - `stopping`: an error that stops everyone, and the stop made at the same tick.
//! - `balance`: `Balance`, the ticks measured and what they show of the run's balance, told as
//!   warnings. It only reads the clock.

mod at_barrier;
mod balance;
mod catch_up;
mod commit;
mod compute;
mod keeping;
mod lists;
mod loaded;
mod manifests;
mod record;
mod replica_run;
mod start;
mod stopping;
mod tick;
mod ticks;
mod voting;
mod write_file;

pub use balance::Balance;
pub use loaded::{Loaded, VoteQueues};
pub use replica_run::{Feeds, ReplicaRun};
