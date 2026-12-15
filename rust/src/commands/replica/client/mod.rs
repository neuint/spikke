//! The questions a replica asks: votes, batches, and the committed result of a tick taken
//! from another replica, each checked against the committed votes before use.
//!
//! Its modules:
//!
//! - `asking`: `Client`: who is asked, directly or through others.
//! - `votes`: votes pushed, asked for, and the committed vote of a tick.
//! - `download`: downloads in pieces: a batch, the results held, digest words.
//! - `lists`: the lists of a result, their length judged before they are downloaded.
//! - `result`: the committed result of a tick taken into RAM, whole or only what differs.
//! - `result_in_file`: the same taken into the file (`file` tier and `sync`).

mod asking;
mod download;
mod lists;
mod result;
mod result_in_file;
mod votes;

pub use asking::Client;
pub use result::Base;
pub use votes::push_votes;
