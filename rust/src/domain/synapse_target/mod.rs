//! The host's copy of the `synapseTarget` section: for each node, the list of the nodes that
//! have a synapse to it.
//!
//! Layout, byte for byte: a `u64` little-endian "first empty byte" (the free pointer), then one
//! `u64` head for each node of the file (the byte of its list's first entry, 0 for an empty
//! list), then the heap of entries. An entry is the source's coordinates, a `u16` for each
//! dimension (dimension 0 first, as in an edge's "to"), the `u32` little-endian index of the
//! synapse among the source's edges ([`NO_INDEX`] for one added by `connect`), and a `u64` link
//! to the next entry of the list, 0 for the last. An entry taken out of a list leaves a hole of
//! zeros, and the free pointer doesn't move back, until a barrier finds the holes taking more
//! bytes than the entries in use: then the heap is compacted ([`SynapseTargets::compact`]), by a
//! rule of the lists alone, so every tier, every run in pieces and every replica of a file
//! compacts at the same tick, to the same bytes.
//!
//! In reading order:
//!
//! - `targets`: `SynapseTargets`, the host's copy of the section.
//! - `layout`: the free pointer, a head for each record, and the entries.
//! - `checked`: a section read from a file or taken from a peer, refused unless whole.
//! - `lists`: one list at a time: appending, removing, walking.
//! - `located`: where each synapse's entry is, found without walking.
//! - `moves`: the changes of destination a tick made, in the order rule.
//! - `connect`: a synapse a neuron asked to add, and the part its destination is in.
//! - `barrier`: what a barrier does to the lists.
//! - `compact`: compaction, in place.
//! - `view`: the lists of one chunk, as the GPU reads them.
//! - `targets_builder`: the section of a new file, built entry after entry.
//! - `list_sizes`: the bytes each record's list takes: what a run plans from.

mod barrier;
mod checked;
mod compact;
mod connect;
mod layout;
mod list_sizes;
mod lists;
mod located;
mod moves;
mod targets;
mod targets_builder;
#[cfg(test)]
mod testing;
mod view;

pub use barrier::Linked;
pub use connect::{Connect, connect_record_words, route_connects};
pub use layout::{DESTINATION_RECORD_BYTES, HEADS_START, entry_bytes, heads_bytes};
#[cfg(test)]
pub use layout::{Entry, NO_INDEX};
pub use list_sizes::ListSizes;
pub use located::dense_located;
pub use moves::{DestinationChange, Moves, OwnMove};
pub use targets::SynapseTargets;
pub use targets_builder::{TargetsBuilder, new_section_bytes};
pub use view::check_fits;
