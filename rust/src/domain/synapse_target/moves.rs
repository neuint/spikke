//! The changes of destination a tick made, in the order rule: a synapse's own result first,
//! then the edits of the neurons that asked.

/// A change of where a synapse leads, asked for by an edit during a tick. Indices are in the
/// space; `by` is the `(requester, k)` of the edit (`None` only in the order of [`Moves`]: a
/// synapse's own result, which is an [`OwnMove`]). The field order makes `Ord` the order the
/// changes apply in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DestinationChange {
    pub source: u64,
    pub index: u32,
    pub by: Option<(u64, u32)>,
    pub destination: u64,
}

/// A synapse whose own result in a tick leads elsewhere than it did: the synapse's index in the
/// space (its source's index · `EDGES` + its index among the source's edges, which a [`Shape`]
/// keeps in a `u64`) and the node it leads to now. 16 bytes, where a [`DestinationChange`] takes
/// 48: a tick may move every synapse of the network.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OwnMove {
    pub synapse: u64,
    pub destination: u64,
}

impl OwnMove {
    /// The move of synapse `index` of `source`, both indices in the space, to `destination`, in a
    /// network of `edges` synapses per node.
    #[must_use]
    pub fn new(source: u64, index: u32, edges: u64, destination: u64) -> OwnMove {
        OwnMove {
            synapse: source * edges + u64::from(index),
            destination,
        }
    }

    /// The source and the index among its edges of the synapse, in a network of `edges` synapses
    /// per node.
    #[must_use]
    pub fn source_and_index(&self, edges: u64) -> (u64, u32) {
        let index = u32::try_from(self.synapse % edges).expect("an index among EDGES is a u32");
        (self.synapse / edges, index)
    }
}

/// The changes of destination of a tick: the synapses' own results ([`OwnMove`]), and the edits
/// that set a destination ([`DestinationChange`], each with its `by`). Both sorted, in place:
/// the own results by synapse, the edits by the edit rule's order (source, index, the node that
/// asked). Together they apply in the order of the rule: of each synapse, its own result first,
/// then its edits, and the last wins ([`final_destinations`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Moves {
    own: Vec<OwnMove>,
    edited: Vec<DestinationChange>,
}

impl Moves {
    /// The moves of `own` and `edited`, sorted in place. Every change of `edited` has a `by`.
    #[must_use]
    pub fn new(mut own: Vec<OwnMove>, mut edited: Vec<DestinationChange>) -> Moves {
        debug_assert!(
            edited.iter().all(|change| change.by.is_some()),
            "an edit's change of destination names who asked"
        );
        // Unstable sorts need no buffer, and values that compare equal are equal.
        own.sort_unstable();
        edited.sort_unstable();
        Moves { own, edited }
    }

    /// The synapses' own results, sorted by synapse.
    #[cfg(test)]
    #[must_use]
    pub fn own(&self) -> &[OwnMove] {
        &self.own
    }

    /// How many changes there are, own and edited.
    #[must_use]
    pub fn len(&self) -> usize {
        self.own.len() + self.edited.len()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.own.is_empty() && self.edited.is_empty()
    }
}

impl Moves {
    /// Every change, as a [`DestinationChange`] (`by: None` for an own result), in the order they
    /// apply in: by source, index and who asked, a synapse's own result before its edits. `edges`
    /// is `EDGES` of the network. Holds nothing but the iterators.
    pub fn in_order(&self, edges: u64) -> impl Iterator<Item = DestinationChange> + '_ {
        let mut own = self.own.iter().peekable();
        let mut edited = self.edited.iter().peekable();
        std::iter::from_fn(move || {
            let own_key = own.peek().map(|change| change.source_and_index(edges));
            let edited_key = edited.peek().map(|change| (change.source, change.index));
            match (own_key, edited_key) {
                (Some(a), Some(b)) if b < a => edited.next().copied(),
                (Some((source, index)), _) => own.next().map(|change| DestinationChange {
                    source,
                    index,
                    by: None,
                    destination: change.destination,
                }),
                (None, _) => edited.next().copied(),
            }
        })
    }
}

/// Where each synapse of `moves` ends: `(source, index, destination)`, by source and then index,
/// taking the last change of each synapse in the edit rule's order ([`Moves::in_order`]).
/// `edges` is `EDGES` of the network. Holds nothing but the iterators.
pub fn final_destinations(moves: &Moves, edges: u64) -> impl Iterator<Item = (u64, u32, u64)> + '_ {
    let mut changes = moves.in_order(edges).peekable();
    std::iter::from_fn(move || {
        let first: DestinationChange = changes.next()?;
        let mut destination: u64 = first.destination;
        while let Some(later) =
            changes.next_if(|change| (change.source, change.index) == (first.source, first.index))
        {
            destination = later.destination;
        }
        Some((first.source, first.index, destination))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::synapse_target::testing;

    #[test]
    fn final_destinations_take_the_last_change() {
        let finals = |changes: &[DestinationChange]| -> Vec<(u64, u32, u64)> {
            final_destinations(&testing::moves(changes), 2).collect()
        };
        let mut changes = testing::scenario_changes();
        assert_eq!(finals(&changes), [(4, 1, 2)]);
        changes.reverse();
        assert_eq!(finals(&changes), [(4, 1, 2)]);
        changes.swap(0, 1);
        assert_eq!(finals(&changes), [(4, 1, 2)]);
    }

    #[test]
    fn own_moves_take_16_bytes() {
        assert_eq!(size_of::<OwnMove>(), 16);
        let one = OwnMove::new(7, 2, 3, 9);
        assert_eq!(one.synapse, 23);
        assert_eq!(one.source_and_index(3), (7, 2));
    }

    #[test]
    fn the_merge_keeps_the_order_of_the_rule() {
        // The rule, as all the changes in one list: by source, index and who asked, own first,
        // and the last of each synapse wins.
        let reference = |changes: &[DestinationChange]| -> Vec<(u64, u32, u64)> {
            let mut sorted: Vec<DestinationChange> = changes.to_vec();
            sorted.sort();
            let mut finals: Vec<(u64, u32, u64)> = Vec::new();
            for change in sorted {
                match finals.last_mut() {
                    Some(last) if (last.0, last.1) == (change.source, change.index) => {
                        last.2 = change.destination;
                    }
                    _ => finals.push((change.source, change.index, change.destination)),
                }
            }
            finals
        };
        let mut next = testing::numbers(1);
        for round in 0..200 {
            let edges: u64 = 1 + next(4);
            let mut changes: Vec<DestinationChange> = Vec::new();
            let mut owned: Vec<(u64, u32)> = Vec::new();
            for _ in 0..next(30) {
                let (source, index) = (next(6), next(edges) as u32);
                let by = match next(3) {
                    // One own result a synapse.
                    0 if !owned.contains(&(source, index)) => {
                        owned.push((source, index));
                        None
                    }
                    _ => Some((next(6), next(3) as u32)),
                };
                if by.is_none()
                    || !changes
                        .iter()
                        .any(|c| (c.source, c.index, c.by) == (source, index, by))
                {
                    changes.push(testing::change(source, index, by, next(6)));
                }
            }
            let own: Vec<OwnMove> = changes
                .iter()
                .filter(|change| change.by.is_none())
                .map(|change| OwnMove::new(change.source, change.index, edges, change.destination))
                .collect();
            let edited: Vec<DestinationChange> = changes
                .iter()
                .filter(|change| change.by.is_some())
                .copied()
                .collect();
            let moves = Moves::new(own, edited);
            assert_eq!(moves.len(), changes.len());
            let merged: Vec<(u64, u32, u64)> = final_destinations(&moves, edges).collect();
            assert_eq!(merged, reference(&changes), "round {round}: {changes:?}");
        }
        // An edit wins over the synapse's own result, and the later edit over the earlier.
        let changes = [
            testing::change(2, 1, Some((0, 1)), 4),
            testing::change(2, 1, None, 3),
            testing::change(2, 1, Some((0, 0)), 5),
            testing::change(1, 1, None, 0),
            testing::change(2, 0, Some((4, 0)), 1),
        ];
        let finals: Vec<(u64, u32, u64)> =
            final_destinations(&testing::moves(&changes), 2).collect();
        assert_eq!(finals, [(1, 1, 0), (2, 0, 1), (2, 1, 4)]);
    }
}
