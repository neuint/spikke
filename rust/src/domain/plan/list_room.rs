//! The room a run keeps for its lists: twice the section, what its barriers hold, and the
//! check of all of it against the RAM budget before a section is read.

use crate::domain::format::Shape;
use crate::domain::plan::barrier::{
    Barrier, CONNECT_LIST_BYTES, DENSE_LOCATED_BYTES, EDITED_HOST_BYTES, LOCATED_ENTRY_BYTES,
    MOVE_HOST_BYTES,
};
use crate::domain::synapse_target;
use crate::platform::error;
use crate::platform::gpu::GpuLimits;

/// How many times its size a run keeps for the `synapseTarget` section in RAM, and for the view
/// of a chunk's lists on the GPU: the section or the view, and room for it to grow to twice its
/// size as synapses move (entries are appended, and holes taken back only when they outweigh the
/// entries) and are added. Lists past it stop the run; what the barriers until then append past
/// it is counted on top ([`Barrier::past_room`]).
pub const SECTION_RESERVE: u64 = 2;

/// Bytes a `synapseTarget` section of `section` bytes may grow by in a run before its lists
/// outgrow the room [`plan`] reserves past it in RAM: one section, whatever the chunks leave of
/// the budget. Lists past it stop the run (`barrier::outgrown`).
#[must_use]
pub fn section_room(section: u64) -> u64 {
    section.saturating_mul(SECTION_RESERVE - 1)
}

/// Bytes a `synapseTarget` section of `section` bytes of a file of `shape` may grow by in a run,
/// at most: its room ([`section_room`]), and the appends of the barriers past it
/// ([`Barrier::past_room`]). What the file may take on disk past its length, and what the run's
/// copy of the section may take past it in RAM.
#[must_use]
pub fn section_growth(section: u64, shape: Shape, barrier: &Barrier) -> u64 {
    if !barrier.ticks {
        return 0;
    }
    section_room(section).saturating_add(barrier.past_room.saturating_mul(barrier.appends(shape)))
}

/// The most bytes a `synapseTarget` section of `section` bytes of a file of `shape` may take in a
/// run: itself and [`section_growth`]. A replica refuses lists past it that another names.
#[must_use]
pub fn lists_bound(section: u64, shape: Shape, barrier: &Barrier) -> u64 {
    section.saturating_add(section_growth(section, shape, barrier))
}

/// Host bytes the lists of a file of `shape` whose `synapseTarget` section is `section` bytes
/// long take in a run whose barriers are `barrier`, at most: the section as it may grow
/// ([`lists_bound`]), twice on memory the GPU shares, where its views are RAM too; the `located`
/// map, dense for a whole network ([`DENSE_LOCATED_BYTES`] a synapse), else
/// [`LOCATED_ENTRY_BYTES`] for each entry that much room holds; what a barrier holds for each move
/// ([`MOVE_HOST_BYTES`]), each edit's change of destination ([`EDITED_HOST_BYTES`]) and each
/// synapse to add ([`CONNECT_LIST_BYTES`]); and a replica's logged
/// changes of destination. A heap is compacted in place, with no copy. For `create`
/// ([`Barrier::NONE`]) the section alone.
#[must_use]
pub fn list_reserve(section: u64, shape: Shape, barrier: &Barrier, limits: &GpuLimits) -> u64 {
    if !barrier.ticks {
        return section;
    }
    let bound = lists_bound(section, shape, barrier);
    // The map is made by the first barrier that moves a synapse.
    let located = if barrier.moves == 0 {
        0
    } else if synapse_target::dense_located(shape) {
        shape.edge_count().saturating_mul(DENSE_LOCATED_BYTES)
    } else {
        let heads = synapse_target::heads_bytes(shape.nodes);
        let entries = bound.saturating_sub(heads) / synapse_target::entry_bytes(shape.dimensions);
        entries.saturating_mul(LOCATED_ENTRY_BYTES)
    };
    bound
        .saturating_mul(1 + u64::from(limits.shared_memory))
        .saturating_add(located)
        .saturating_add(barrier.moves.saturating_mul(MOVE_HOST_BYTES))
        .saturating_add(barrier.edits.saturating_mul(EDITED_HOST_BYTES))
        .saturating_add(barrier.connects.saturating_mul(CONNECT_LIST_BYTES))
        .saturating_add(barrier.logged)
}

/// The lists of one file a run keeps in RAM: the length of its `synapseTarget` section (from its
/// header), its shape, and its barrier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeptLists {
    pub section: u64,
    pub shape: Shape,
    pub barrier: Barrier,
}

impl KeptLists {
    /// The most bytes the section may take in the run ([`lists_bound`]).
    #[must_use]
    pub fn bound(&self) -> u64 {
        lists_bound(self.section, self.shape, &self.barrier)
    }
}

/// Host bytes the lists of `files` take for a run ([`list_reserve`]). Refuses them when they pass
/// `ram_bytes`, the RAM budget, before anything else is planned: one is a file's (a replica's,
/// with its log), several are the parts of a network run together. It needs only the lengths the
/// headers give, so a run checks it before it reads a list, and [`plan`] again. Returns the bytes.
pub fn check_sections_in_ram(
    files: &[KeptLists],
    limits: &GpuLimits,
    ram_bytes: u64,
) -> error::Result<u64> {
    let mut reserved: u64 = 0;
    for file in files {
        reserved = reserved.saturating_add(list_reserve(
            file.section,
            file.shape,
            &file.barrier,
            limits,
        ));
    }
    if reserved <= ram_bytes {
        return Ok(reserved);
    }
    if files.len() > 1 {
        return Err(format!(
            "the synapseTarget sections of the parts, room for them to double and what a barrier \
             holds of them, kept in RAM for the run, need {reserved} bytes, more than the budget \
             of {ram_bytes} (pass --ram-budget)"
        )
        .into());
    }
    if let Some(file) = files.first()
        && !file.barrier.ticks
    {
        return Err(format!(
            "the synapseTarget section of the new file, built in RAM, needs {reserved} bytes of \
             host memory, more than the RAM budget of {ram_bytes} (pass --ram-budget, or split \
             the network into shards with --shard)"
        )
        .into());
    }
    let copy = if limits.shared_memory {
        " (its GPU copy is RAM too)"
    } else {
        ""
    };
    if let Some(file) = files.first()
        && file.barrier.logged > 0
    {
        return Err(format!(
            "the synapseTarget section, room for it to double and what a barrier holds of it, and \
             the changes of destination of the batches of the last {} ticks (the network file's log), \
             kept in RAM for the run, need {reserved} bytes of host memory{copy}, more than the \
             RAM budget of {ram_bytes} (pass --ram-budget, or set a shorter log in the network file)",
            file.barrier.log
        )
        .into());
    }
    Err(format!(
        "the synapseTarget section, room for it to double and what a barrier holds of it, kept in \
         RAM for the run, need {reserved} bytes of host memory{copy}, more than the RAM budget of \
         {ram_bytes} (pass --ram-budget, or split the network into shards with --shard)"
    )
    .into())
}

#[cfg(test)]
mod tests;
