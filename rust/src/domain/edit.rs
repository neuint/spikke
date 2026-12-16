//! Edits of synapses that neurons ask for in a tick (a model's `change`, see `shaders/core/api.wesl`).
//! A tick leaves them in an outbox on the GPU, and the host applies them at the barrier, once
//! every chunk and every shard has run the tick: after the synapses' own results, sorted by
//! [`Edit`]'s order, so the result is the same in every tier and however the network is split.

use std::cmp;
use std::mem;
use std::ops::Range;

use crate::domain::format::{self, Dimensions, EDGE_INFO_BYTES, EDGE_VERSION_BYTES, Shape};

/// What [`Edit::source`] is when the neuron named a position outside the space.
pub const OUTSIDE: u64 = u64::MAX;

/// Words of one edit record in the GPU's outbox, in a space that uses `dimensions` dimensions:
/// the source's position, the index, the flags, two info words, the destination's position, the
/// requester's index in its file and `k`. `EDIT_RECORD_SIZE` in `shaders/core/constants.wesl`.
#[must_use]
pub fn record_words(dimensions: u64) -> u64 {
    2 * dimensions + 6
}

/// An edit of one synapse that a neuron asked for in a tick. Neurons are given by their index in
/// the space. The fields are in the order edits are applied in: by synapse (its source, then its
/// index among the source's synapses), then by the neuron that asked and its `k`. Each sets only
/// what it marks, and a later one wins.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Edit {
    /// The neuron the synapse belongs to; [`OUTSIDE`] for a position outside the space.
    pub source: u64,
    /// Which of its synapses, from 0.
    pub index: u32,
    /// The neuron that asked.
    pub requester: u64,
    /// Which of the requester's changes of the tick it is, `0..CHANGES`.
    pub k: u32,
    /// The synapse's new info bytes, if the edit sets them.
    pub info: Option<[u8; 5]>,
    /// The neuron the synapse leads to from the next tick on, if the edit sets it.
    pub destination: Option<u64>,
}

/// Sorts `edits` out to the shards that store their synapses: list `k` holds those whose source
/// is in `ranges[k]` (node indices in the space, ranges that don't overlap), in [`Edit`]'s order.
/// An edit whose source is in no range is left out. The edits are moved, never copied: a tick's
/// edits are held whole (see `domain/plan`), and the list of a single range is `edits` itself.
#[must_use]
pub fn route_edits(mut edits: Vec<Edit>, ranges: &[Range<u64>]) -> Vec<Vec<Edit>> {
    edits.retain(|edit| ranges.iter().any(|range| range.contains(&edit.source)));
    edits.sort_unstable();
    // Sorted by source, the edits of each range are next to each other: each list is split off
    // the end, from the range that starts last on.
    let mut last_first: Vec<usize> = (0..ranges.len()).collect();
    last_first.sort_unstable_by_key(|&shard| cmp::Reverse(ranges[shard].start));
    let mut routed: Vec<Vec<Edit>> = vec![Vec::new(); ranges.len()];
    for shard in last_first {
        let start = edits.partition_point(|edit| edit.source < ranges[shard].start);
        routed[shard] = if start == 0 {
            mem::take(&mut edits)
        } else {
            edits.split_off(start)
        };
    }
    routed
}

/// Sets what `edit` marks in `record`, one edge record of a space of `dimensions`: its info
/// bytes, where it leads, or both. The version byte is never changed.
///
/// # Panics
///
/// If `record` isn't an edge record of the space, or the destination isn't in it (see
/// [`is_valid`]).
pub fn apply_edit(record: &mut [u8], edit: &Edit, dimensions: Dimensions) {
    assert_eq!(
        record.len() as u64,
        dimensions.edge_bytes(),
        "an edge record of a {dimensions} space"
    );
    let to =
        to_usize(EDGE_VERSION_BYTES)..to_usize(EDGE_VERSION_BYTES + dimensions.edge_to_bytes());
    if let Some(destination) = edit.destination {
        format::encode_position(&dimensions.position(destination), &mut record[to.clone()]);
    }
    if let Some(info) = &edit.info {
        record[to.end..to.end + to_usize(EDGE_INFO_BYTES)].copy_from_slice(info);
    }
}

/// Converts a record size; `usize` is 64 bits on every supported target.
fn to_usize(bytes: u64) -> usize {
    usize::try_from(bytes).expect("usize is 64 bits on supported targets")
}

/// Whether `edit` names a synapse that exists in the network of `shape`, and a destination in
/// its space: an index below the edges per node, and a source in the space.
#[must_use]
pub fn is_valid(edit: &Edit, shape: Shape) -> bool {
    let nodes = shape.dimensions.node_count();
    u64::from(edit.index) < shape.edges_per_node
        && edit.source < nodes
        && edit
            .destination
            .is_none_or(|destination| destination < nodes)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::format::Shard;

    fn edit(source: u64, index: u32, requester: u64, k: u32) -> Edit {
        Edit {
            source,
            index,
            requester,
            k,
            info: Some([requester as u8, k as u8, 0, 0, 0]),
            destination: None,
        }
    }

    #[test]
    #[expect(
        clippy::single_range_in_vec_init,
        reason = "the one range of a whole network"
    )]
    fn edits_sort_by_synapse_then_requester() {
        let sorted = [
            edit(0, 0, 7, 1),
            edit(0, 1, 2, 0),
            edit(0, 1, 2, 1),
            edit(0, 1, 3, 0),
            edit(5, 0, 0, 1),
            edit(5, 0, 1, 0),
            edit(9, 2, 4, 0),
        ];
        let mut edits = sorted.to_vec();
        edits.reverse();
        edits.swap(1, 4);
        edits.sort();
        assert_eq!(edits, sorted);

        // Two shards, 0..6 and 6..12; an edit to a node outside both is left out.
        let mut jumbled = sorted.to_vec();
        jumbled.reverse();
        jumbled.push(edit(12, 0, 1, 0));
        let routed = route_edits(jumbled.clone(), &[0..6, 6..12]);
        assert_eq!(routed, [sorted[..6].to_vec(), sorted[6..].to_vec()]);
        // The ranges in another order, and one that holds no edit.
        let routed = route_edits(jumbled.clone(), &[6..12, 12..20, 0..6]);
        assert_eq!(
            routed,
            [
                sorted[6..].to_vec(),
                vec![edit(12, 0, 1, 0)],
                sorted[..6].to_vec()
            ]
        );
        let routed = route_edits(jumbled, &[1..5, 20..30]);
        assert_eq!(routed, [vec![], vec![]], "edits of no range are left out");
        // One range takes every edit in it.
        assert_eq!(route_edits(sorted.to_vec(), &[0..12]), [sorted.to_vec()]);
    }

    #[test]
    fn apply_edit_sets_only_marked_fields() {
        // A space of two dimensions: a record is the version byte, two coordinates and 5 info
        // bytes.
        let dimensions = Dimensions::try_new(&[300, 7]).unwrap();
        let record: Vec<u8> = (1..=10).collect();
        let bare = Edit {
            info: None,
            ..edit(0, 0, 0, 0)
        };

        let mut info = record.clone();
        let only_info = Edit {
            info: Some([21, 22, 23, 24, 25]),
            ..bare.clone()
        };
        apply_edit(&mut info, &only_info, dimensions);
        assert_eq!(info, [1, 2, 3, 4, 5, 21, 22, 23, 24, 25]);

        // Node 1201 of a 300 × 7 space is at (1, 4).
        let mut to = record.clone();
        let only_destination = Edit {
            destination: Some(1201),
            ..bare.clone()
        };
        apply_edit(&mut to, &only_destination, dimensions);
        assert_eq!(to, [1, 1, 0, 4, 0, 6, 7, 8, 9, 10]);

        let mut both = record.clone();
        let edit = Edit {
            info: Some([0; 5]),
            destination: Some(299),
            ..bare.clone()
        };
        apply_edit(&mut both, &edit, dimensions);
        assert_eq!(both, [1, 43, 1, 0, 0, 0, 0, 0, 0, 0]);

        let mut none = record.clone();
        apply_edit(&mut none, &bare, dimensions);
        assert_eq!(none, record);
    }

    #[test]
    fn an_edit_to_a_missing_synapse_is_invalid() {
        // 8 neurons with 3 synapses each.
        let shape = Shape::try_new(Dimensions::try_new(&[8]).unwrap(), 3).unwrap();
        assert!(is_valid(&edit(7, 2, 0, 0), shape));
        assert!(!is_valid(&edit(7, 3, 0, 0), shape), "index past EDGES");
        assert!(!is_valid(&edit(8, 0, 0, 0), shape), "source past the space");
        assert!(!is_valid(&edit(OUTSIDE, 0, 0, 0), shape), "source outside");
        let away = Edit {
            destination: Some(8),
            ..edit(0, 0, 0, 0)
        };
        assert!(!is_valid(&away, shape), "destination outside");
        // A shard's edits are judged by the whole network: any source in the space.
        let dimensions = Dimensions::try_new(&[8]).unwrap();
        let half = Shape::try_new_shard(dimensions, 3, Shard::try_new(0, 2).unwrap(), 1).unwrap();
        assert!(is_valid(&edit(7, 0, 0, 0), half));
    }
}
