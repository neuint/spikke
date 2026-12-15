//! Votes and the commit rule: pure, no I/O.
//!
//! A replica that finished a tick of its shard signs a vote for the digest of its result. A
//! tick of a shard is committed when as many replicas as the shard's quorum voted for the same
//! digest; everyone who holds those votes accepts that result, so there is no coordinator. A
//! vote is as good from a relay as from its author: the signature is in it.
//!
//! Its modules:
//!
//! - `components`: what a vote is cast on: the digest of a tick's result, made of its parts.
//! - `signed`: a vote, signed, and its bytes on the link.
//! - `tally`: the commit rule: the votes of each tick, the quorum, the evidence.

mod components;
mod signed;
mod tally;
#[cfg(test)]
mod testing;

pub use components::{Batch, Components};
pub use signed::Vote;
pub use tally::{Evidence, Rule, Tally};
