//! The ticks of the parts of a network, with the barrier after each.

use std::time::Duration;

use crate::commands::ticks::in_ram;
use crate::commands::ticks::part::Part;
use crate::commands::ticks::part_tick;
use crate::commands::ticks::parts_barrier;
use crate::commands::ticks::tick_run::Feeds;
use crate::domain::format::Shape;
use crate::engine::barrier::Outgrown;
use crate::engine::report;
use crate::engine::watch::{Phase as RunPhase, Watch};
use crate::platform::error;
use crate::platform::interrupt::Interrupt;
use crate::platform::pause;
use crate::platform::progress::{Phase, Progress};

/// What the ticks of the parts of a network did.
pub(super) struct Ticked {
    /// The ticks that ran.
    pub(super) ticks: u64,
    /// The signals that went between parts.
    pub(super) signals: u64,
    /// The edits that named an edge that doesn't exist.
    pub(super) dropped_edits: u64,
    /// Whether the lists of a part outgrew their room before the last tick asked for, which
    /// ended the run (see [`Moved::outgrown`]): of the first part that did.
    pub(super) outgrown: Option<Outgrown>,
}

/// How many ticks a run was asked for, and how long it waits before each (`--delay`).
#[derive(Clone, Copy)]
pub(super) struct Pace {
    pub(super) asked: u64,
    pub(super) delay: Duration,
}

/// Runs up to `pace.asked` ticks of the parts of a network, each after the wait of
/// `pace.delay`, with the barrier after each: every part has run the tick before any of them is
/// given what the others sent. A Ctrl-C ends the run at a barrier, where every part is at the
/// same tick. At the barrier the edits of edges are applied too, to the part that stores each
/// edge.
pub(super) fn tick_parts(
    parts: &mut [Part],
    shapes: &[Shape],
    watches: &[Watch],
    feeds: &mut Feeds,
    pace: Pace,
    interrupt: &Interrupt,
) -> error::Result<Ticked> {
    let asked = pace.asked;
    let first_tick = parts[0].processor.tick();
    let bytes_per_tick: u64 = shapes.iter().map(Shape::total_bytes).sum();
    let bar = Progress::start(Phase::Processing, bytes_per_tick.saturating_mul(asked));
    let mut ticked = Ticked {
        ticks: 0,
        signals: 0,
        dropped_edits: 0,
        outgrown: None,
    };
    show_start(parts, watches)?;
    // For each part, whether the outputs of the tick before were read back; none ran yet.
    let mut kept_before: Option<Vec<bool>> = None;
    while ticked.ticks < asked {
        // The wait before the tick (`--delay`): the monitor is shown the parts meanwhile, the
        // socket's clients answer the tick before, and a Ctrl-C ends the wait, and the run
        // with this tick.
        pause::wait(pace.delay, || {
            match &kept_before {
                Some(kept) => show_tick(parts, watches, kept)?,
                None => show_start(parts, watches)?,
            }
            Ok(interrupt.is_set())
        })?;
        let (results, kept) = part_tick::run_tick(parts, shapes, watches, feeds, &bar, interrupt)?;
        ticked.ticks += 1;
        // A Ctrl-C ends the run at a barrier, where every part is at the same tick.
        let ctrl_c = interrupt.take_stop();
        ticked.signals += results.sent.len() as u64;
        let passed = parts_barrier::pass(parts, shapes, results)?;
        ticked.dropped_edits += passed.dropped_edits;
        // Lists that outgrew their room end the run here, unless this was its last tick anyway.
        if ticked.ticks < asked {
            ticked.outgrown = passed.outgrown;
        }
        let stop = ctrl_c || ticked.outgrown.is_some();
        let another_follows = !stop && ticked.ticks < asked;
        parts_barrier::end_tick(parts, shapes, feeds, another_follows)?;
        show_tick(parts, watches, &kept)?;
        kept_before = Some(kept);
        if ctrl_c {
            report::announce_stop(first_tick + ticked.ticks);
        }
        if stop {
            break;
        }
    }
    bar.finish();
    Ok(ticked)
}

/// Shows the monitor the parts held in RAM as the run found them, before its first tick.
fn show_start(parts: &mut [Part], watches: &[Watch]) -> error::Result<()> {
    for (part, watch) in parts.iter_mut().zip(watches) {
        if !part.in_file {
            let (processor, plan) = (&part.processor, &part.plan);
            in_ram::show(
                Some(watch),
                processor,
                plan,
                &mut part.nodes,
                &part.edges,
                None,
            )?;
        }
    }
    Ok(())
}

/// Shows the monitor every part as a tick left it: the tick count of a part that stays in its
/// file, and the records of one held in RAM, with its outputs when they were read back (`kept`,
/// a flag for each part) or are still on the GPU.
fn show_tick(parts: &mut [Part], watches: &[Watch], kept: &[bool]) -> error::Result<()> {
    for ((part, watch), &kept) in parts.iter_mut().zip(watches).zip(kept) {
        if part.in_file {
            watch.at(part.processor.tick(), RunPhase::Computing);
            continue;
        }
        let last = if kept || part.plan.chunk_count == 1 {
            part.outputs.as_deref_mut()
        } else {
            None
        };
        let (processor, plan) = (&part.processor, &part.plan);
        in_ram::show(
            Some(watch),
            processor,
            plan,
            &mut part.nodes,
            &part.edges,
            last,
        )?;
    }
    Ok(())
}
