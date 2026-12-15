//! What the barriers of a run hold of the lists in RAM: the moves, edits and connects of a
//! tick, and the map that finds each synapse's entry.

use std::ops::Range;

use crate::domain::format::Shape;
use crate::domain::plan::asks::Asks;
use crate::domain::synapse_target::{self, Connect, DestinationChange, Linked, OwnMove};

/// How many times its length a vector filled by pushing may hold: it doubles when it is full.
const PUSHED: u64 = 2;

/// Host bytes the barrier holds for each synapse whose destination it takes a change of, at
/// worst: the 16-byte [`OwnMove`] of its own result (the tick's, or a batch's), its join to the
/// list it moves to, `(source, index, record)`, and the two [`Linked`] of its removal and its
/// append, each in a vector filled by pushing ([`PUSHED`]); and the four byte ranges of the
/// section those give a write of the file tier (`synapse_target::Applied::written`). 208 bytes.
/// An edit's change of destination is [`EDITED_HOST_BYTES`] more.
pub const MOVE_HOST_BYTES: u64 = PUSHED
    * (size_of::<OwnMove>() + size_of::<(u64, u32, u64)>() + 2 * size_of::<Linked>()) as u64
    + 4 * size_of::<Range<u64>>() as u64;

/// Host bytes of the change of destination of an edit that sets one, which the barrier holds
/// besides the edit ([`EDIT_HOST_BYTES`]): its [`DestinationChange`], with who asked, in a vector
/// filled by pushing ([`PUSHED`]). 96 bytes.
pub const EDITED_HOST_BYTES: u64 = PUSHED * size_of::<DestinationChange>() as u64;

/// Host bytes the barrier holds for its lists for each synapse to add that may join them: its
/// [`Connect`] as the lists take it (routed to the part it leads into, or from a replica's batch),
/// its join and its [`Linked`], each in a vector filled by pushing ([`PUSHED`]), and the two byte
/// ranges of the section a write of the file tier covers for it. 144 bytes, besides what
/// [`CONNECT_HOST_BYTES`] counts of the tick's own (whose join it counts again: one from another
/// shard has one too).
pub const CONNECT_LIST_BYTES: u64 = PUSHED
    * (size_of::<Connect>() + size_of::<(u64, u32, u64)>() + size_of::<Linked>()) as u64
    + 2 * size_of::<Range<u64>>() as u64;

/// Host bytes of the `located` map of a part's lists (`synapse_target::Located`), per list entry,
/// at its largest: a hash map of 25-byte buckets, `(source, index)` to a record and a control
/// byte, which grows to twice its buckets when it is 7/8 full and holds both tables while it does,
/// so up to 3 × 8/7 buckets an entry. 88 bytes.
pub const LOCATED_ENTRY_BYTES: u64 = 88;

/// Host bytes of the `located` map of a whole network's lists, per synapse: the record of the list
/// that holds it, as a `u32`, by the synapse's index in the space.
pub const DENSE_LOCATED_BYTES: u64 = 4;

/// What a barrier of a run of a file holds for its lists, besides what its own neurons ask for
/// ([`Asks`]): the synapses whose moves it takes, the edits that may set a destination and the
/// synapses to add that may join them, how many barriers may append past the room, and for a
/// replica the changes of destination of the batches it keeps. [`list_reserve`] counts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Barrier {
    /// Whether ticks run: then the section has its room, and on memory the GPU shares the GPU's
    /// views of it are RAM too. `create` runs none: it builds the section once, and the GPU holds
    /// no view.
    pub ticks: bool,
    /// Synapses whose changes of destination a barrier takes, at most one change each that counts
    /// (the last): the file's own, of a whole network, a part run alone or each of the parts run
    /// together, which share them (together they are the network's); of a replica the
    /// network's, which come in the batches of every shard.
    pub moves: u64,
    /// Edits that may set a destination, `CHANGES` a neuron: as for `moves`.
    pub edits: u64,
    /// Neurons whose synapse to add, one a tick each with `connect`, may join the lists: as for
    /// `moves`. 0 for a model without `connect`.
    pub connects: u64,
    /// Barriers whose appends the lists may hold past the room ([`section_room`]): the one that
    /// passed it, and for a replica the one of the tick a common stop may run past it, at most
    /// one, since no replica passes a barrier without every shard. 0 when no tick runs (`create`).
    pub past_room: u64,
    /// A replica's `log` (the manifest's): the ticks whose batches it keeps, besides the one being
    /// computed. 0 for a run of one process.
    pub log: u64,
    /// Bytes of the changes of destination in the batches a replica keeps for `log + 1` ticks:
    /// its own to every shard, each with all of them, and those of every other shard to it.
    pub logged: u64,
}

impl Barrier {
    /// No barrier: `create`, which runs no tick and keeps the section it builds, nothing more.
    pub const NONE: Barrier = Barrier {
        ticks: false,
        moves: 0,
        edits: 0,
        connects: 0,
        past_room: 0,
        log: 0,
        logged: 0,
    };

    /// The barrier of a run of one process over a file of `shape`, run by a model that asks for
    /// `asks`: a whole network, a part alone, or one of the parts of a network run together.
    #[must_use]
    pub fn of_file(shape: Shape, asks: Asks) -> Barrier {
        Barrier {
            ticks: true,
            moves: shape.edge_count(),
            edits: u64::from(asks.changes).saturating_mul(shape.nodes),
            connects: u64::from(asks.connects) * shape.nodes,
            past_room: 1,
            log: 0,
            logged: 0,
        }
    }

    /// The barrier of a replica of the shard of `shape`, one of `shards`, run by a model that asks
    /// for `asks`, which keeps the batches of `log` ticks: every shard's batch carries every change
    /// of destination its tick made (its synapses' own results and its neurons' edits), a record
    /// of `DESTINATION_RECORD_BYTES` each, to every shard.
    #[must_use]
    pub fn of_replica(shape: Shape, asks: Asks, shards: u64, log: u64) -> Barrier {
        let network = shape.dimensions.node_count();
        let changes = u64::from(asks.changes);
        let moves = network.saturating_mul(shape.edges_per_node);
        let edits = changes.saturating_mul(network);
        // The records of the changes of one shard's tick: its own synapses' and its edits'.
        let own = shape
            .edge_count()
            .saturating_add(changes.saturating_mul(shape.nodes));
        let kept = shards
            .saturating_sub(1)
            .saturating_mul(own)
            .saturating_add(moves.saturating_add(edits));
        Barrier {
            ticks: true,
            moves,
            edits,
            connects: u64::from(asks.connects) * network,
            past_room: 2,
            log,
            logged: log
                .saturating_add(1)
                .saturating_mul(kept)
                .saturating_mul(synapse_target::DESTINATION_RECORD_BYTES as u64),
        }
    }

    /// The bytes one barrier may append to the lists of a file of `shape` at most: an entry for
    /// every synapse whose move it takes and every synapse to add.
    #[must_use]
    pub fn appends(&self, shape: Shape) -> u64 {
        self.moves
            .saturating_add(self.connects)
            .saturating_mul(synapse_target::entry_bytes(shape.dimensions))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_barrier_holds_costs_what_it_names() {
        assert_eq!(MOVE_HOST_BYTES, 208);
        assert_eq!(EDITED_HOST_BYTES, 96);
        assert_eq!(CONNECT_LIST_BYTES, 144);
        assert_eq!(LOCATED_ENTRY_BYTES, 88);
        assert_eq!(DENSE_LOCATED_BYTES, 4);
        assert_eq!(synapse_target::DESTINATION_RECORD_BYTES, 33);
    }
}
