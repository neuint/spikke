//! The barrier of a tick of the parts of a network: every part gets what the others sent it,
//! the edits of its synapses and the changes of its lists, and only then does any end the tick.

use crate::commands::ticks::part::Part;
use crate::commands::ticks::part_tick::Results;
use crate::commands::ticks::tick_run::Feeds;
use crate::domain::format::Shape;
use crate::engine::barrier::{self, Outgrown};
use crate::engine::sections;
use crate::platform::error;

/// What the barrier of a tick found.
pub(super) struct Passed {
    /// The edits that named a synapse that doesn't exist.
    pub(super) dropped_edits: u64,
    /// The first part whose lists outgrew their room at this barrier, if one did.
    pub(super) outgrown: Option<Outgrown>,
}

/// The barrier of a tick: every part has run it, and nothing of it is read before every part
/// has what the others sent it. Delivers the signals of `results`, applies the edits to the part
/// that stores each synapse, and makes every part's lists follow the moves of every part's
/// synapses and take the synapses that lead into it.
pub(super) fn pass(
    parts: &mut [Part],
    shapes: &[Shape],
    results: Results,
) -> error::Result<Passed> {
    let Results {
        sent,
        edits,
        moved,
        connects,
    } = results;
    let barrier = barrier::route_barrier(edits, moved, connects, shapes)?;
    let dropped_edits = barrier.dropped;
    let incoming = barrier::route(&sent, shapes)?;
    let mut outgrown: Option<Outgrown> = None;
    for ((((part, incoming), &shape), edits), connects) in parts
        .iter_mut()
        .zip(incoming)
        .zip(shapes)
        .zip(barrier.edits)
        .zip(barrier.connects)
    {
        part.processor.deliver(&incoming)?;
        // After what the synapses made of themselves, and read from the next tick on.
        if part.in_file {
            part.edges_written += barrier::apply_edits_in_file(&mut part.file, &edits)?;
        } else {
            let records =
                barrier::apply_edits_in_ram(shape, &mut part.edges, &mut part.changes, &edits);
            if part.plan.chunk_count == 1 {
                part.processor.write_edges(&part.edges, &records)?;
            }
        }
        // Then the lists, which every part changes for the moves of every part's synapses,
        // and to which it adds the synapses that lead into it.
        let moved = barrier::move_lists(
            &mut part.processor,
            &mut part.targets,
            part.section_cap,
            &barrier.destinations,
            &connects,
        )?;
        if part.in_file {
            sections::write_list_changes(&mut part.file, &mut part.targets, &moved.written)?;
        }
        if outgrown.is_none() {
            outgrown = moved.outgrown;
        }
    }
    Ok(Passed {
        dropped_edits,
        outgrown,
    })
}

/// Ends the tick of every part. When another tick follows, each part first takes the inputs of
/// that tick: every part stops at the same tick, and none takes the inputs of a tick that won't
/// run.
pub(super) fn end_tick(
    parts: &mut [Part],
    shapes: &[Shape],
    feeds: &mut Feeds,
    another_follows: bool,
) -> error::Result<()> {
    // What the socket's clients sent goes to the next tick, when there is one.
    let live = if another_follows {
        feeds.take_live()
    } else {
        Vec::new()
    };
    for (part, &shape) in parts.iter_mut().zip(shapes) {
        if another_follows {
            feeds.deliver_next(&mut part.processor, shape, &live)?;
        }
        part.processor.end_tick()?;
    }
    feeds.end_tick(parts[0].processor.tick());
    Ok(())
}
