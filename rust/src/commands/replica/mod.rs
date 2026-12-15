//! One replica of a shard in a run of several processes: `spikke run NETWORK`, where the
//! network file says what the run is and which replica this machine is, and `spikke sync
//! NETWORK`.
//!
//! Every replica of a shard computes every tick on the same state. One that finished signs a
//! vote for the digest of its result (`domain/vote`); a tick of a shard is committed when as many
//! replicas as its quorum voted the same. At the barrier a replica takes, for each shard (its
//! own too), the batch that shard's committed result names, of signals and of edits of this
//! shard's synapses, checks it against the vote, delivers the signals, applies the edits, and
//! only then ends the tick. A replica that finds a tick of its shard committed before it
//! computed it, or that voted something else, doesn't compute: it takes the result from a
//! replica that has it and checks it against the committed digest.
//!
//! Replicas talk only over the link (`platform/link`): one question and one answer per connection,
//! from and to the keys of the network file. Nothing here trusts an answer: votes are signed, and
//! batches and results are compared with what the committed votes say.
//!
//! In reading order:
//!
//! - `run`: the command: checks, the plan, the records, the threads that answer, then the run
//!   on the main thread.
//! - `prepare`: what the command does before the threads start: the plan from the lists, the
//!   socket and the link, the records loaded for the first tick.
//! - `run_replica`: that run from its start to what it says at the end.
//! - `sync`: `spikke sync`: a file brought to where the replicas of its shard are.
//! - `options`: the network file a process was given and its replica of it, and the check
//!   of its shard.
//! - `main_thread`: a tick computed, voted for, committed and ended at a barrier; the file
//!   written; the stop every replica makes together.
//! - `shared`: what every thread of a replica knows.
//! - `server`: the questions a replica answers.
//! - `client`: the questions it asks, and the results it takes.
//! - `batch`: the batch of a tick from one shard to another, as bytes.
//! - `words`: the digest words of a result against the vote that names them.
//! - `timing`: how long a replica waits, and how much it keeps for the others.
//! - `hooks`: test-only environment hooks.

mod batch;
mod client;
mod hooks;
mod main_thread;
mod options;
mod prepare;
mod run;
mod run_replica;
mod server;
mod shared;
mod sync;
mod timing;
mod words;

pub use options::ReplicaOptions;
pub use run::run;
pub use sync::sync;
