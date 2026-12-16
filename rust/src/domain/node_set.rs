//! A set of nodes of a network, as a network file names them: runs of consecutive nodes in the
//! order written, none named twice. The order matters: it is the order of the outputs a run
//! sends.

use std::ops::Range;

/// Runs of consecutive nodes, in the order written, none overlapping another.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NodeSet {
    ranges: Vec<Range<u64>>,
}

impl NodeSet {
    /// The set of `ranges`, in that order. Refuses an empty run and a node named twice.
    pub fn try_new(ranges: Vec<Range<u64>>) -> Result<NodeSet, String> {
        if let Some(empty) = ranges.iter().find(|range| range.is_empty()) {
            return Err(format!("{}..{} names no node", empty.start, empty.end));
        }
        let mut sorted = ranges.clone();
        sorted.sort_unstable_by_key(|range| range.start);
        for pair in sorted.windows(2) {
            if pair[1].start < pair[0].end {
                return Err(format!("node {} is named twice", pair[1].start));
            }
        }
        Ok(NodeSet { ranges })
    }

    /// The runs, in the order written.
    #[must_use]
    pub fn ranges(&self) -> &[Range<u64>] {
        &self.ranges
    }

    /// Whether `node` is one of the set.
    #[must_use]
    pub fn contains(&self, node: u64) -> bool {
        self.ranges.iter().any(|range| range.contains(&node))
    }

    /// How many nodes the set holds.
    #[must_use]
    pub fn len(&self) -> u64 {
        self.ranges
            .iter()
            .map(|range| range.end - range.start)
            .sum()
    }

    /// Whether the set holds no node.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_order_written() {
        let set = NodeSet::try_new(vec![10..12, 0..4, 5..6]).expect("a set");
        assert_eq!(set.ranges(), &[10..12, 0..4, 5..6]);
        assert_eq!(set.len(), 7);
        assert!(set.contains(5) && set.contains(11) && !set.contains(4) && !set.contains(12));
    }

    #[test]
    fn refuses_a_node_named_twice_and_an_empty_run() {
        let twice = NodeSet::try_new(vec![0..4, 10..12, 3..5]).expect_err("overlap");
        assert!(twice.contains("node 3 is named twice"), "{twice}");
        let empty = NodeSet::try_new(vec![Range { start: 4, end: 4 }]).expect_err("empty");
        assert!(empty.contains("4..4 names no node"), "{empty}");
        assert!(NodeSet::try_new(vec![0..4, 4..8]).is_ok());
    }
}
