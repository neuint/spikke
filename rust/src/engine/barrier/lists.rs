//! The incoming lists at the barrier: they follow the synapses that moved and get those that
//! were added, go back to the GPU, and end the run when they outgrow the room planned for them.

use std::ops::Range;

use crate::domain::synapse_target::{self, Connect, Moves, SynapseTargets};
use crate::engine::chunk_processor::ChunkProcessor;
use crate::platform::error;

/// Why the lists of a file outgrew the room a run planned for them (see [`Moved::outgrown`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outgrown {
    /// The section grew past the room kept for it in RAM ([`section_cap`]).
    Section,
    /// The view of the lists of the chunk of the nodes `chunk` of the file grew to `bytes`, past
    /// the `room` bytes the GPU holds for a chunk's view (`plan::view_capacity`).
    View {
        chunk: Range<u64>,
        bytes: u64,
        room: u64,
    },
}

/// What [`move_lists`] did to the lists of a file at a barrier.
#[derive(Debug, Default)]
pub struct Moved {
    /// The byte ranges of the section it changed (see [`synapse_target::Applied::written`]):
    /// none when no list did, the whole section when the barrier compacted it.
    pub written: Vec<Range<u64>>,
    /// Whether the lists grew past the room the run planned for them: the section past its room
    /// in RAM, or the view of a chunk past the GPU's buffer. The GPU wasn't given them, so no
    /// tick may read them in this run. It ends with this tick, and the next one plans for the
    /// lists as they are ([`outgrown`]).
    pub outgrown: Option<Outgrown>,
}

/// Whether `targets` outgrew the room of the run of `processor`: the section past `section_cap`
/// bytes ([`section_cap`]), or the view of a chunk past what the GPU holds for one. The section
/// first: of lists past both, it is what a run of other budgets would have stopped at too.
pub fn outgrown_lists(
    processor: &ChunkProcessor,
    targets: &SynapseTargets,
    section_cap: u64,
) -> Option<Outgrown> {
    if targets.used_bytes() > section_cap {
        return Some(Outgrown::Section);
    }
    let (chunk, bytes) = largest_chunk_view(targets, processor.chunk_nodes());
    if !processor.has_room_for(bytes) {
        let room = processor.view_capacity();
        return Some(Outgrown::View { chunk, bytes, room });
    }
    None
}

/// The chunk of `chunk_nodes` nodes (the last one may be shorter) whose view of `targets` is the
/// longest, the first of those, and the length of that view (`SynapseTargets::view`): walked
/// list by list, with nothing held but the sums.
fn largest_chunk_view(targets: &SynapseTargets, chunk_nodes: u64) -> (Range<u64>, u64) {
    let nodes = targets.node_count();
    let mut largest: (Range<u64>, u64) = (0..0, 0);
    let mut first = 0u64;
    while first < nodes {
        let chunk = first..(first + chunk_nodes).min(nodes);
        let count = chunk.end - chunk.start;
        let bytes = synapse_target::heads_bytes(count) + targets.list_bytes(chunk.start, count);
        if bytes > largest.1 {
            largest = (chunk.clone(), bytes);
        }
        first = chunk.end;
    }
    largest
}

/// Puts the lists `targets`, past the room the run planned for them, where the ticks up to a
/// common stop of replicas read them: a view buffer that holds the longest view of a chunk, grown
/// once when the plan's doesn't (`ChunkProcessor::grow_view`, an error if the GPU has no room),
/// and for a file of one chunk that view itself ([`upload_lists`]). Only replicas run past lists
/// that outgrew their room, for at most one tick: no replica passes a barrier without every shard,
/// and one that is behind its group leaves the run where its lists outgrew.
pub fn fit_lists(processor: &mut ChunkProcessor, targets: &SynapseTargets) -> error::Result<()> {
    let (_, bytes) = largest_chunk_view(targets, processor.chunk_nodes());
    if !processor.has_room_for(bytes) {
        processor.grow_view(bytes)?;
    }
    upload_lists(processor, targets)
}

/// Puts the lists `targets` on the GPU for the ticks that follow, if the file of `processor` is
/// one chunk that stays there: its view of every record. A streamed chunk takes its own view
/// with its records (`ChunkProcessor::tick_chunk`).
pub fn upload_lists(processor: &mut ChunkProcessor, targets: &SynapseTargets) -> error::Result<()> {
    if processor.chunk_nodes() < targets.node_count() {
        return Ok(());
    }
    processor.set_view(&targets.view(0, targets.node_count()))
}

/// Makes the lists of a file follow `moves`, the tick's changes of destination
/// ([`destination_changes`]), and adds `connects`, the synapses the tick's neurons asked to add
/// that lead into the file (a part's of [`route_barrier`]), at the barrier: after the edits and
/// before `end_tick`, so the next tick reads them. On the host, then, when they are still in the
/// room the run planned for them (`section_cap` bytes of RAM, and the GPU's view buffer for every
/// chunk: [`outgrown_lists`]), on the GPU for a file of one chunk ([`upload_lists`]); a streamed
/// chunk takes them with its records. A barrier whose holes outweigh the entries in use compacts
/// the lists (`SynapseTargets::apply_barrier`), and then the whole section is written: a
/// compaction is never put off, so it comes at the same tick in every tier.
pub fn move_lists(
    processor: &mut ChunkProcessor,
    targets: &mut SynapseTargets,
    section_cap: u64,
    moves: &Moves,
    connects: &[Connect],
) -> error::Result<Moved> {
    let applied = targets.apply_barrier(moves, connects);
    let written = applied.written(targets);
    if written.is_empty() {
        return Ok(Moved::default());
    }
    if applied.linked.is_empty() {
        // Only a compaction: the lists are those of before, and so is every view, which is
        // always compact. Nor did the section grow.
        return Ok(Moved {
            written,
            outgrown: None,
        });
    }
    if let Some(outgrown) = outgrown_lists(processor, targets, section_cap) {
        return Ok(Moved {
            written,
            outgrown: Some(outgrown),
        });
    }
    upload_lists(processor, targets)?;
    Ok(Moved {
        written,
        outgrown: None,
    })
}

/// The error of a run that the lists stopped (see [`Moved::outgrown`]) once its files were
/// written, whole at `tick`.
#[must_use]
pub fn outgrown(tick: u64, why: &Outgrown) -> String {
    let past = match why {
        Outgrown::Section => "grew past the room this run planned for them".to_string(),
        Outgrown::View { chunk, bytes, room } => format!(
            "of nodes {}..{} grew to {bytes} bytes on the GPU, past the {room} this run holds \
             there for a chunk's lists,",
            chunk.start, chunk.end
        ),
    };
    format!(
        "the incoming lists (synapseTarget) {past} at tick {tick}: run again to go on; the next \
         run plans for the lists as they are"
    )
}
