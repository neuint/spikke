//! What the tests of this folder share.

use crate::domain::format::{Dimensions, Shape};
use crate::domain::plan::asks::Asks;
use crate::domain::plan::barrier::Barrier;
use crate::domain::plan::budgets::Budgets;
use crate::domain::plan::tier::Plan;
use crate::domain::synapse_target::ListSizes;
use crate::platform::error;
use crate::platform::gpu::GpuLimits;

pub const GIB: u64 = 1 << 30;

pub(super) const MIB: u64 = 1 << 20;

pub(super) fn radeon() -> GpuLimits {
    GpuLimits::new(3_221_225_472, 3_221_225_472, false)
}

/// Spaces of 5 dimensions have 16-byte edges, so with 3 edges a node takes 17 + 48 = 65
/// bytes, and 77 of the GPU with an index for each edge in the list of those a tick
/// changed; a chunk's staging buffer for their records comes on top, 16 MiB for a large
/// chunk. A line has 8-byte edges.
pub(super) fn shape(sizes: &[u32], edges: u64) -> Shape {
    Shape::try_new(Dimensions::try_new(sizes).unwrap(), edges).unwrap()
}

/// What a model with `CHANGES = changes` and no `connect` asks for.
pub(super) fn edits(changes: u32) -> Asks {
    Asks {
        changes,
        connects: false,
    }
}

/// A file with no lists to plan for, as `create` makes one.
pub(super) fn none() -> ListSizes {
    ListSizes::none()
}

/// A run whose barriers change no list: the section and its room.
pub(super) const STILL: Barrier = Barrier {
    ticks: true,
    ..Barrier::NONE
};

/// [`super::plan`] with barriers that change no list, so the lists are only the section and
/// its room: what the tests of the chunks plan with ([`STILL`]).
pub(super) fn plan(
    shape: Shape,
    asks: Asks,
    lists: &ListSizes,
    limits: &GpuLimits,
    budgets: &Budgets,
) -> error::Result<Plan> {
    super::plan(shape, asks, lists, &STILL, limits, budgets)
}

pub(super) fn budgets(gpu_bytes: u64, ram_bytes: u64) -> Budgets {
    Budgets {
        gpu_bytes,
        ram_bytes,
    }
}

/// The lists of a file of `nodes` records, each `bytes` long, in a compact section.
pub(super) fn uniform(nodes: u64, bytes: u64) -> ListSizes {
    let list_bytes = vec![bytes; nodes as usize];
    ListSizes::from_list_bytes(&list_bytes, 8 + 8 * nodes + bytes * nodes)
}
