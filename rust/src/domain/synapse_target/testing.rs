//! What the tests of this folder share.

use crate::domain::format::{Dimensions, Position, Shape};
use crate::domain::synapse_target::moves::{DestinationChange, Moves, OwnMove};
use crate::domain::synapse_target::targets::SynapseTargets;

pub(super) fn shape() -> Shape {
    Shape::try_new(Dimensions::try_new(&[5]).unwrap(), 2).unwrap()
}

pub(super) fn pos(first: u32) -> Position {
    let mut position: Position = [0; crate::domain::format::MAX_DIMENSIONS];
    position[0] = first;
    position
}

pub(super) fn built() -> SynapseTargets {
    let mut targets = SynapseTargets::new(shape());
    for (source, to, index) in [
        (3, 0, 0),
        (1, 2, 0),
        (4, 0, 1),
        (2, 0, 0),
        (0, 4, 1),
        (3, 2, 1),
    ] {
        targets.append(to, &pos(source), index);
    }
    targets
}

pub(super) fn firsts(targets: &SynapseTargets, record: u64) -> Vec<(u32, u32)> {
    targets
        .entries(record)
        .iter()
        .map(|entry| (entry.source[0], entry.index))
        .collect()
}

pub(super) fn change(
    source: u64,
    index: u32,
    by: Option<(u64, u32)>,
    destination: u64,
) -> DestinationChange {
    DestinationChange {
        source,
        index,
        by,
        destination,
    }
}

/// `changes` as a barrier takes them: those with no `by` as the own results of a network of
/// 2 synapses per node.
pub(super) fn moves(changes: &[DestinationChange]) -> Moves {
    let own: Vec<OwnMove> = changes
        .iter()
        .filter(|change| change.by.is_none())
        .map(|change| OwnMove::new(change.source, change.index, 2, change.destination))
        .collect();
    let edited: Vec<DestinationChange> = changes
        .iter()
        .filter(|change| change.by.is_some())
        .copied()
        .collect();
    Moves::new(own, edited)
}

pub(super) fn scenario_changes() -> Vec<DestinationChange> {
    vec![
        change(4, 1, None, 3),
        change(4, 1, Some((2, 0)), 1),
        change(4, 1, Some((2, 1)), 2),
    ]
}

pub(super) fn small_file() -> Shape {
    Shape {
        nodes: 3,
        ..shape()
    }
}

pub(super) fn small() -> SynapseTargets {
    let mut targets = SynapseTargets::new(small_file());
    for (source, to, index) in [(3, 0, 0), (4, 0, 1), (2, 0, 0), (1, 2, 0)] {
        targets.append(to, &pos(source), index);
    }
    targets
}

/// A small generator of numbers below `bound`, the same in every run.
pub(super) fn numbers(seed: u64) -> impl FnMut(u64) -> u64 {
    let mut state: u64 = seed;
    move |bound: u64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) % bound
    }
}
