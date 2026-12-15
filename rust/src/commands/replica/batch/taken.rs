//! What a shard takes from the batches committed to it in a tick: the signals into its
//! inboxes, the edits of its synapses, and the changes of its lists.

use std::error::Error;
use std::ops::Range;

use crate::commands::replica::batch::records::BatchRecords;
use crate::domain::edit::{self, Edit};
use crate::domain::format::Shape;
use crate::domain::synapse_target::{Connect, DestinationChange, Moves, OwnMove};
use crate::engine::chunk_processor::Incoming;
use crate::platform::error;

/// What the committed batches a shard of `shape` takes in a tick, `taken` (each with the shard
/// that sent it), change of its lists: every change of destination of the network's synapses,
/// in the order they apply in, and the synapses to add that lead into the shard, in the order
/// they are added in. `ranges` are the node ranges of every shard. An error if a batch holds a
/// change its shard can't have made (of a synapse that isn't its own, unless one of its neurons
/// asked for it), of a synapse that doesn't exist or to a node outside the space, or a synapse
/// to add that doesn't come from its shard or lead into this one: a committed batch is what a
/// quorum voted, but the lists can't follow those.
pub fn list_changes(
    taken: Vec<(u32, BatchRecords)>,
    shape: Shape,
    ranges: &[Range<u64>],
) -> error::Result<(Moves, Vec<Connect>)> {
    let nodes = shape.dimensions.node_count();
    let edges = shape.edges_per_node;
    let held = shape.first_node..shape.first_node + shape.nodes;
    let mut own: Vec<OwnMove> = Vec::new();
    let mut edited: Vec<DestinationChange> = Vec::new();
    let mut connects: Vec<Connect> = Vec::new();
    for (from, records) in taken {
        let Some(sender) = ranges.get(from as usize) else {
            return Err(format!("a batch from shard {from}, which isn't one").into());
        };
        let refused = |what: String| -> Box<dyn Error> {
            format!("a committed batch of shard {from} {what}, which the lists can't follow").into()
        };
        for change in &records.destinations {
            let made_by = change.by.map_or(change.source, |(requester, _)| requester);
            if !sender.contains(&made_by)
                || change.source >= nodes
                || u64::from(change.index) >= shape.edges_per_node
                || change.destination >= nodes
            {
                return Err(refused(format!(
                    "moves synapse {} of node {} to node {}",
                    change.index, change.source, change.destination
                )));
            }
        }
        for connect in &records.connects {
            if !sender.contains(&connect.source) || !held.contains(&connect.to) {
                return Err(refused(format!(
                    "adds a synapse from node {} to node {}",
                    connect.source, connect.to
                )));
            }
        }
        // Each batch's records are let go as they are taken.
        for change in records.destinations {
            match change.by {
                None => own.push(OwnMove::new(
                    change.source,
                    change.index,
                    edges,
                    change.destination,
                )),
                Some(_) => edited.push(change),
            }
        }
        connects.extend_from_slice(&records.connects);
    }
    connects.sort();
    Ok((Moves::new(own, edited), connects))
}

/// Adds `signals`, those of a batch, to `inboxes`, the inbox section of a file with `channels`
/// values per node: what `deliver` does on the GPU.
pub fn add_to_inboxes(inboxes: &mut [u8], channels: u32, signals: &[Incoming]) {
    for record in signals {
        if record.channel >= channels {
            continue;
        }
        let at = (record.node as usize * channels as usize + record.channel as usize) * 4;
        if let Some(value) = inboxes.get_mut(at..at + 4) {
            let sum = i32::from_le_bytes((&*value).try_into().expect("4 bytes"))
                .wrapping_add(record.amount);
            value.copy_from_slice(&sum.to_le_bytes());
        }
    }
}

/// The edits of the batches a shard of `shape` takes in a tick, `edits`, in the order they are
/// applied in. An error if one isn't of a synapse the shard holds: a committed batch is what a
/// quorum voted, but an edit of a synapse elsewhere can't be applied here.
pub fn edits_of_shard(mut edits: Vec<Edit>, shape: Shape) -> error::Result<Vec<Edit>> {
    let held = shape.first_node..shape.first_node + shape.nodes;
    if let Some(away) = edits
        .iter()
        .find(|edit| !edit::is_valid(edit, shape) || !held.contains(&edit.source))
    {
        return Err(format!(
            "a committed batch edits synapse {} of node {}, which isn't one of this shard's",
            away.index, away.source
        )
        .into());
    }
    edits.sort_unstable();
    Ok(edits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_batch_adds_to_inboxes_as_the_gpu_would() {
        let mut inboxes = vec![0u8; 3 * 2 * 4];
        inboxes[8..12].copy_from_slice(&5i32.to_le_bytes());
        let signals: Vec<Incoming> = [(1u32, 0u32, -7i32), (2, 1, 3), (2, 2, 9), (9, 0, 1)]
            .into_iter()
            .map(|(node, channel, amount)| Incoming {
                node,
                channel,
                amount,
            })
            .collect();
        add_to_inboxes(&mut inboxes, 2, &signals);
        let values: Vec<i32> = inboxes
            .chunks_exact(4)
            .map(|v| i32::from_le_bytes(v.try_into().unwrap()))
            .collect();
        // A channel the model doesn't have and a node the file doesn't have are left out.
        assert_eq!(values, [0, 0, -2, 0, 0, 3]);
    }
}
