//! The batch of a tick from one shard to another, as bytes: signals, edits, changes of
//! destination and synapses to add; and what a shard takes from the batches committed to it.
//!
//! Its modules:
//!
//! - `records`: the records of a batch and their sizes.
//! - `encode`: what a tick sent to each shard, as bytes.
//! - `decode`: the records of a batch from its bytes.
//! - `taken`: what a shard takes from the batches committed to it.

mod decode;
mod encode;
mod records;
mod taken;
#[cfg(test)]
mod testing;

pub use decode::records_of;
pub use encode::batches_of;
pub use records::{BatchRecords, EMPTY_BATCH};
pub use taken::{add_to_inboxes, edits_of_shard, list_changes};
#[cfg(test)]
pub use testing::batches_of_changes;
