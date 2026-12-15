//! What the tests of this folder share.

use std::ops::Range;

use crate::commands::replica::batch::encode;
use crate::domain::edit::Edit;
use crate::domain::synapse_target::{Connect, DestinationChange, Moves, OwnMove};
use crate::engine::chunk_processor::Sent;
use crate::platform::error;

/// `EDGES` of the networks of the tests of batches.
pub(super) const EDGES: u64 = 2;

/// [`batches_of`] with the changes of destination `changes` as a tick takes them: those with
/// no `by` as the synapses' own results.
pub fn batches_of_changes(
    sent: &[Sent],
    edits: Vec<Edit>,
    changes: &[DestinationChange],
    connects: &[Connect],
    ranges: &[Range<u64>],
) -> error::Result<Vec<Vec<u8>>> {
    let own: Vec<OwnMove> = changes
        .iter()
        .filter(|change| change.by.is_none())
        .map(|change| OwnMove::new(change.source, change.index, EDGES, change.destination))
        .collect();
    let edited: Vec<DestinationChange> = changes
        .iter()
        .filter(|change| change.by.is_some())
        .copied()
        .collect();
    let moves = Moves::new(own, edited);
    encode::batches_of(sent, edits, &moves, EDGES, connects, ranges)
}
