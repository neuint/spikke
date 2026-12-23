//! Where each edge's entry is: the record whose list holds it, found without walking.

use std::collections::HashMap;

use crate::domain::edge_target::targets::EdgeTargets;
use crate::domain::format::Shape;

/// Whether the `located` map of the lists of a file of `shape` is dense ([`Located`]): a file of
/// the whole network, whose records fit a `u32` short of its largest.
#[must_use]
pub fn dense_located(shape: Shape) -> bool {
    shape.nodes == shape.dimensions.node_count() && shape.nodes < u64::from(u32::MAX)
}

/// Where each edge of a file's lists is: the record of the list that holds it, by the
/// edge's index in the space and its index among its source's edges.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Located {
    /// For a file of the whole network ([`dense_located`]): the record of every edge of the
    /// space, `u32::MAX` for none, by `source · EDGES + index`. 4 bytes an edge.
    Dense(Vec<u32>),
    /// For a part: only the edges its lists hold.
    Sparse(HashMap<(u64, u32), u64>),
}

impl Located {
    /// The record of the list that holds edge `index` of `source`, in a network of `edges`
    /// edges per node.
    pub(super) fn get(&self, source: u64, index: u32, edges: u64) -> Option<u64> {
        match self {
            Located::Dense(records) => {
                let record = records[EdgeTargets::index(source * edges + u64::from(index))];
                (record != u32::MAX).then_some(u64::from(record))
            }
            Located::Sparse(map) => map.get(&(source, index)).copied(),
        }
    }

    pub(super) fn insert(&mut self, source: u64, index: u32, edges: u64, record: u64) {
        match self {
            Located::Dense(records) => {
                let record = u32::try_from(record).expect("a dense map's records are u32");
                records[EdgeTargets::index(source * edges + u64::from(index))] = record;
            }
            Located::Sparse(map) => {
                map.insert((source, index), record);
            }
        }
    }

    pub(super) fn remove(&mut self, source: u64, index: u32, edges: u64) {
        match self {
            Located::Dense(records) => {
                records[EdgeTargets::index(source * edges + u64::from(index))] = u32::MAX;
            }
            Located::Sparse(map) => {
                map.remove(&(source, index));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::edge_target::testing;

    #[test]
    fn a_whole_file_locates_densely_and_a_part_sparsely() {
        assert!(dense_located(testing::shape()));
        assert!(!dense_located(testing::small_file()));
        let mut whole = testing::built();
        whole.apply_barrier(&testing::moves(&[testing::change(4, 1, None, 2)]), &[]);
        let Some(Located::Dense(records)) = &whole.located else {
            panic!("a whole file's map is dense: {:?}", whole.located);
        };
        assert_eq!(records.len(), 10, "one record an edge of the space");
        assert_eq!(records[2 * 4 + 1], 2);
        assert_eq!(records[2 * 3], 0);
        assert_eq!(records[2 * 2 + 1], u32::MAX, "in no list");
        let mut part = testing::small();
        part.apply_barrier(&testing::moves(&[testing::change(4, 1, None, 2)]), &[]);
        let Some(Located::Sparse(map)) = &part.located else {
            panic!("a part's map is sparse: {:?}", part.located);
        };
        assert_eq!(map.get(&(4, 1)), Some(&2));
        assert_eq!(map.len(), 4);
    }
}
