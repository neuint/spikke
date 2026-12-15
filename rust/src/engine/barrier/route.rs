//! What a tick asked for, sorted out to the parts being run: the signals summed per node and
//! channel, the edits to the parts that store the synapses, the changes of destination and the
//! synapses to add.

use std::collections::BTreeMap;
use std::ops::Range;

use crate::domain::edit::{self, Edit};
use crate::domain::format::Shape;
use crate::domain::synapse_target::{self, Connect, DestinationChange, Moves, OwnMove};
use crate::engine::chunk_processor::{Incoming, Sent};
use crate::platform::error;

/// Sums what the parts sent each other in a tick into what each part receives: for part `k`,
/// one record per node and channel that was sent anything, in the order of the node's index
/// and then the channel. The sums and the order don't depend on the order the signals were
/// sent in, so the same tick always gives the same records.
pub fn route(sent: &[Sent], shapes: &[Shape]) -> error::Result<Vec<Vec<Incoming>>> {
    let mut sums: Vec<BTreeMap<(u32, u32), i32>> = vec![BTreeMap::new(); shapes.len()];
    for signal in sent {
        // Parts are in shard order and cover the space: the receiver's part is the last one
        // that starts at or before it.
        let part = shapes.partition_point(|shape| shape.first_node <= signal.to) - 1;
        let node = signal.to - shapes[part].first_node;
        if node >= shapes[part].nodes {
            return Err(format!("a signal to node {} belongs to no part", signal.to).into());
        }
        let sum = sums[part].entry((node as u32, signal.channel)).or_insert(0);
        *sum = sum.wrapping_add(signal.amount);
    }
    Ok(sums
        .into_iter()
        .map(|sums| {
            sums.into_iter()
                .map(|((node, channel), amount)| Incoming {
                    node,
                    channel,
                    amount,
                })
                .collect()
        })
        .collect())
}

/// What the barrier of a tick applies to the parts being run, after delivering the signals.
pub struct Barrier {
    /// The edits of each part's synapses, in the order they are applied in.
    pub edits: Vec<Vec<Edit>>,
    /// The edits that named a synapse that doesn't exist, dropped.
    pub dropped: u64,
    /// The changes of destination of the parts' synapses (see [`destination_changes`]), which
    /// every part's lists follow.
    pub destinations: Moves,
    /// The synapses to add that lead into each part, in the order they are added in.
    pub connects: Vec<Vec<Connect>>,
}

/// Sorts what a tick asked for out to the parts being run (of `shapes`, in shard order): the
/// edits of synapses, to the parts that store the synapses, each part's in the order they are
/// applied in, the changes of destination, `own` (the parts' own results) and those of the
/// edits, and the synapses to add, `connects`, to the parts their destinations are in. An edit
/// that names a synapse that doesn't exist is dropped and counted. Edits and changes of synapses
/// of a part that isn't in `shapes` (of a part run alone), and synapses to add that lead into
/// one, are dropped too, and not counted.
pub fn route_barrier(
    mut edits: Vec<Edit>,
    own: Vec<OwnMove>,
    mut connects: Vec<Connect>,
    shapes: &[Shape],
) -> error::Result<Barrier> {
    let asked = edits.len();
    edits.retain(|edit| edit::is_valid(edit, shapes[0]));
    let dropped = (asked - edits.len()) as u64;
    let ranges: Vec<Range<u64>> = shapes
        .iter()
        .map(|shape| shape.first_node..shape.first_node + shape.nodes)
        .collect();
    let destinations = destination_changes(own, &edits, &ranges, shapes[0]);
    connects.retain(|connect| ranges.iter().any(|range| range.contains(&connect.to)));
    Ok(Barrier {
        edits: edit::route_edits(edits, &ranges),
        dropped,
        destinations,
        connects: synapse_target::route_connects(&connects, &ranges)?,
    })
}

/// The changes of destination a tick made of the synapses of the parts being run, whose nodes in
/// the space are `ranges`, sorted in the order they apply in: `own`, the synapses' own results
/// (`ChunkProcessor::take_destinations`), and one for each edit of `edits` that sets a
/// destination; the edits must be valid (`edit::is_valid`) in a part of the network, `shape`:
/// a replica takes them from batches, and checks them first. A change of a synapse of no part in
/// `ranges` is dropped, as a part run alone drops the edits of the other parts' synapses. Every
/// part's lists follow all of them (`SynapseTargets::apply_barrier`): a synapse of one part may
/// leave the list of a node of another, or join it.
#[must_use]
pub fn destination_changes(
    mut own: Vec<OwnMove>,
    edits: &[Edit],
    ranges: &[Range<u64>],
    shape: Shape,
) -> Moves {
    debug_assert!(
        edits.iter().all(|edit| edit::is_valid(edit, shape)),
        "an edit of a synapse that doesn't exist: {:?}",
        edits.iter().find(|edit| !edit::is_valid(edit, shape))
    );
    let held = |source: u64| ranges.iter().any(|range| range.contains(&source));
    let edges = shape.edges_per_node;
    own.retain(|change| held(change.source_and_index(edges).0));
    let mut edited: Vec<DestinationChange> = Vec::new();
    for edit in edits {
        if let Some(destination) = edit.destination
            && held(edit.source)
        {
            edited.push(DestinationChange {
                source: edit.source,
                index: edit.index,
                by: Some((edit.requester, edit.k)),
                destination,
            });
        }
    }
    Moves::new(own, edited)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::format::Dimensions;
    use crate::engine::testing;

    /// The changes of a tick are the synapses' own results and the edits that set a destination,
    /// sorted in the order they apply in (own result first, then by requester and `k`); those of
    /// synapses of no part being run are dropped.
    #[test]
    fn destination_changes_merge_own_results_and_edits_of_the_parts_run() {
        let edges = testing::shape().edges_per_node;
        let own = |source: u64, destination: u64| OwnMove::new(source, 0, edges, destination);
        let as_change = |source: u64, destination: u64| DestinationChange {
            source,
            index: 0,
            by: None,
            destination,
        };
        let edited = |source: u64, requester: u64, k: u32, destination: u64| Edit {
            source,
            index: 0,
            requester,
            k,
            info: None,
            destination: Some(destination),
        };
        let by = |source: u64, requester: u64, k: u32, destination: u64| DestinationChange {
            by: Some((requester, k)),
            ..as_change(source, destination)
        };
        let edits = [
            edited(5, 9, 1, 2),
            edited(5, 3, 0, 7),
            testing::edit_of(5, 0, 1, 8),
            edited(1, 0, 0, 4),
            edited(20, 0, 0, 1),
        ];
        let changes = destination_changes(
            vec![own(5, 6), own(30, 0)],
            &edits,
            &[0..10, 18..22],
            testing::shape(),
        );
        assert_eq!(changes.own(), [own(5, 6)]);
        assert_eq!(
            changes.in_order(edges).collect::<Vec<_>>(),
            [
                by(1, 0, 0, 4),
                as_change(5, 6),
                by(5, 3, 0, 7),
                by(5, 9, 1, 2),
                by(20, 0, 0, 1)
            ]
        );
        // A part run alone keeps those of its own synapses.
        let changes = destination_changes(
            vec![own(5, 6)],
            &edits,
            std::slice::from_ref(&(18..22)),
            testing::shape(),
        );
        assert_eq!(changes, Moves::new(Vec::new(), vec![by(20, 0, 0, 1)]));
    }

    /// Edits of synapses that don't exist are dropped before the changes are made of them: one
    /// that gets here is a bug.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "an edit of a synapse that doesn't exist")]
    fn destination_changes_take_only_valid_edits() {
        let edit = Edit {
            source: 5,
            index: 3,
            requester: 1,
            k: 0,
            info: None,
            destination: Some(2),
        };
        let _ = destination_changes(Vec::new(), &[edit], &[0..10], testing::shape());
    }

    #[test]
    fn signals_between_parts_are_summed_and_ordered_per_receiving_part() {
        use crate::domain::format::Shard;
        // 1001 nodes in 3 parts: 0..333, 333..667, 667..1001.
        let dimensions = Dimensions::try_new(&[7, 11, 13]).unwrap();
        let shapes: Vec<Shape> = (0..3)
            .map(|k| Shape::try_new_shard(dimensions, 3, Shard::try_new(k, 3).unwrap(), 9).unwrap())
            .collect();
        let signal = |to: u64, channel: u32, amount: i32| Sent {
            to,
            channel,
            amount,
        };
        let sent = [
            signal(1000, 0, 5),
            signal(333, 1, -2),
            signal(0, 0, 7),
            signal(333, 1, 9),
            signal(666, 0, 1),
            signal(332, 0, i32::MAX),
            signal(332, 0, 1),
            signal(333, 0, 4),
        ];
        let incoming = |node: u32, channel: u32, amount: i32| Incoming {
            node,
            channel,
            amount,
        };
        let routed = route(&sent, &shapes).expect("route");
        assert_eq!(routed[0], [incoming(0, 0, 7), incoming(332, 0, i32::MIN)]);
        assert_eq!(
            routed[1],
            [incoming(0, 0, 4), incoming(0, 1, 7), incoming(333, 0, 1)]
        );
        assert_eq!(routed[2], [incoming(333, 0, 5)]);
        // The same signals in another order give the same records.
        let mut reversed = sent;
        reversed.reverse();
        assert_eq!(route(&reversed, &shapes).expect("route"), routed);
    }
}
