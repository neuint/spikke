//! What a tick sent to each shard, as the bytes of one batch per shard.

use std::collections::BTreeMap;
use std::ops::Range;

use crate::commands::replica::batch::records::{
    BY_EDIT, CONNECT_RECORD_BYTES, DESTINATION_RECORD_BYTES, EDIT_RECORD_BYTES, EMPTY_BATCH,
    SETS_DESTINATION, SETS_INFO, SIGNAL_RECORD_BYTES,
};
use crate::domain::edit::{self, Edit};
use crate::domain::synapse_target::{self, Connect, DestinationChange, Moves};
use crate::engine::chunk_processor::Sent;
use crate::platform::error;

/// What a tick sent to each shard, as the bytes of one batch per shard: four sections, each a
/// `u32` LE count and its records. Signals: a node and channel that was sent anything (the
/// node's index in its file, the channel, the sum), in the order of node and then channel.
/// Edits: those of `edits` whose synapse the shard holds, in [`Edit`]'s order. Changes of
/// destination: all of `destinations`, in the order they apply in (`Moves::in_order`, `edges`
/// the network's `EDGES`), to every shard. Synapses to add: those of
/// `connects` that lead into the shard, sorted. A shard's batch to itself holds the edits of its
/// own synapses. The same signals, edits and changes give the same bytes in whatever order the
/// GPU sent them.
pub fn batches_of(
    sent: &[Sent],
    edits: Vec<Edit>,
    destinations: &Moves,
    edges: u64,
    connects: &[Connect],
    ranges: &[Range<u64>],
) -> error::Result<Vec<Vec<u8>>> {
    let mut sums: Vec<BTreeMap<(u32, u32), i32>> = vec![BTreeMap::new(); ranges.len()];
    for signal in sent {
        let shard = ranges.partition_point(|range| range.start <= signal.to) - 1;
        if signal.to >= ranges[shard].end {
            return Err(format!("a signal to node {} belongs to no shard", signal.to).into());
        }
        let node = (signal.to - ranges[shard].start) as u32;
        let sum = sums[shard].entry((node, signal.channel)).or_insert(0);
        *sum = sum.wrapping_add(signal.amount);
    }
    if let Some(away) = edits
        .iter()
        .find(|edit| !ranges.iter().any(|range| range.contains(&edit.source)))
    {
        return Err(format!(
            "an edit of a synapse of node {} belongs to no shard",
            away.source
        )
        .into());
    }
    let routed = edit::route_edits(edits, ranges);
    let count = destinations.len();
    let mut moves: Vec<u8> = Vec::with_capacity(4 + count * DESTINATION_RECORD_BYTES);
    moves.extend_from_slice(&(count as u32).to_le_bytes());
    for change in destinations.in_order(edges) {
        encode_destination(&change, &mut moves);
    }
    let added = synapse_target::route_connects(connects, ranges)?;
    Ok(sums
        .into_iter()
        .zip(routed)
        .zip(added)
        .map(|((sums, edits), connects)| {
            let mut bytes: Vec<u8> = Vec::with_capacity(
                EMPTY_BATCH.len()
                    + sums.len() * SIGNAL_RECORD_BYTES
                    + edits.len() * EDIT_RECORD_BYTES
                    + moves.len()
                    + connects.len() * CONNECT_RECORD_BYTES,
            );
            bytes.extend_from_slice(&(sums.len() as u32).to_le_bytes());
            for ((node, channel), amount) in sums {
                bytes.extend_from_slice(&node.to_le_bytes());
                bytes.extend_from_slice(&channel.to_le_bytes());
                bytes.extend_from_slice(&amount.to_le_bytes());
            }
            bytes.extend_from_slice(&(edits.len() as u32).to_le_bytes());
            for edit in &edits {
                encode_edit(edit, &mut bytes);
            }
            bytes.extend_from_slice(&moves);
            bytes.extend_from_slice(&(connects.len() as u32).to_le_bytes());
            for connect in &connects {
                bytes.extend_from_slice(&connect.source.to_le_bytes());
                bytes.extend_from_slice(&connect.to.to_le_bytes());
            }
            bytes
        })
        .collect())
}

/// Adds the record of `change` to `out` (see [`DESTINATION_RECORD_BYTES`]).
fn encode_destination(change: &DestinationChange, out: &mut Vec<u8>) {
    let (flags, (requester, k)) = match change.by {
        Some(by) => (BY_EDIT, by),
        None => (0, (0, 0)),
    };
    out.extend_from_slice(&change.source.to_le_bytes());
    out.extend_from_slice(&change.index.to_le_bytes());
    out.push(flags);
    out.extend_from_slice(&requester.to_le_bytes());
    out.extend_from_slice(&k.to_le_bytes());
    out.extend_from_slice(&change.destination.to_le_bytes());
}

/// Adds the edit record of `edit` to `out`.
pub(super) fn encode_edit(edit: &Edit, out: &mut Vec<u8>) {
    let mut flags = 0u8;
    if edit.info.is_some() {
        flags |= SETS_INFO;
    }
    if edit.destination.is_some() {
        flags |= SETS_DESTINATION;
    }
    out.extend_from_slice(&edit.source.to_le_bytes());
    out.extend_from_slice(&edit.index.to_le_bytes());
    out.extend_from_slice(&edit.requester.to_le_bytes());
    out.extend_from_slice(&edit.k.to_le_bytes());
    out.push(flags);
    out.extend_from_slice(&edit.info.unwrap_or_default());
    out.extend_from_slice(&edit.destination.unwrap_or_default().to_le_bytes());
}

#[cfg(test)]
mod tests;
