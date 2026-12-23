//! The ticks of loaded parts, and writing their files.

use std::error::Error;
use std::mem;
use std::time::Duration;

use crate::commands::ticks::in_ram::Resident;
use crate::commands::ticks::overwrite;
use crate::commands::ticks::part::Part;
use crate::commands::ticks::shards::ShardRun;
use crate::commands::ticks::tick_parts::{self, Pace};
use crate::commands::ticks::tick_run::{Feeds, TickRun};
use crate::domain::edge_target::EdgeTargets;
use crate::domain::format::{Shape, Status};
use crate::engine::barrier;
use crate::engine::chunk_processor::ChunkProcessor;
use crate::engine::report;
use crate::engine::sections::{self, Outcome};
use crate::engine::watch::Phase as RunPhase;
use crate::platform::error;
use crate::platform::interrupt::Interrupt;
use crate::platform::progress::{self, Phase};
use crate::platform::size;

/// Runs the ticks of loaded parts and writes their files.
pub(super) fn finish_shards(run: ShardRun) -> error::Result<()> {
    let ShardRun {
        mut parts,
        shapes,
        watches,
        mut feeds,
        asked,
        delay,
        first_tick,
        interrupt,
        start,
    } = run;

    let streamed = mark_streamed(&mut parts, interrupt)?;
    let corrupted = |err: Box<dyn Error>| -> Box<dyn Error> {
        if streamed.is_empty() {
            err
        } else {
            format!("{err}; corrupted: {}", streamed.join(", ")).into()
        }
    };
    let pace = Pace { asked, delay };
    let ticked = tick_parts::tick_parts(&mut parts, shapes, watches, &mut feeds, pace, interrupt)
        .map_err(corrupted)?;
    for (part, watch) in parts.iter().zip(watches) {
        watch.at(part.processor.tick(), RunPhase::Writing);
    }
    feeds.finish().map_err(corrupted)?;
    let ticks = ticked.ticks;
    if ticks < asked && ticked.outgrown.is_none() {
        println!("stopped by Ctrl-C after {ticks} of {asked} ticks");
    }
    let last_tick = first_tick + ticks;

    let gpu_time = read_back(&mut parts).map_err(corrupted)?;
    complete_streamed(&mut parts, ticks, interrupt).map_err(corrupted)?;
    overwrite_held(&mut parts, ticks, interrupt)?;
    println!(
        "done: {} parts overwritten in {}: {ticks} ticks, now at tick {last_tick}, {} \
         signals between parts, all {} nodes processed, {} edge record(s) written (GPU time {})",
        parts.len(),
        progress::human_duration(start.elapsed()),
        ticked.signals,
        shapes.iter().map(|shape| shape.nodes).sum::<u64>(),
        parts.iter().map(|part| part.edges_written).sum::<u64>(),
        progress::human_duration(gpu_time)
    );
    report::print_dropped(ticked.dropped_edits);
    if let Some(why) = ticked.outgrown {
        return Err(barrier::outgrown(last_tick, &why).into());
    }
    Ok(())
}

/// Marks the parts that stay in their files "being written", before the first tick: a part in
/// the file tier is changed by every tick, and is whole again only at the end. Returns their
/// paths, which an error from then on names as corrupted.
fn mark_streamed(parts: &mut [Part], interrupt: &Interrupt) -> error::Result<Vec<String>> {
    let streamed: Vec<String> = parts
        .iter()
        .filter(|part| part.in_file)
        .map(|part| part.path.display().to_string())
        .collect();
    if !streamed.is_empty() {
        if interrupt.is_set() {
            return Err("interrupted: every file unchanged".into());
        }
        eprintln!(
            "WARNING: {} now being overwritten, tick by tick (the file tier). One Ctrl-C ends the \
             run with the tick it came in; anything else (a second Ctrl-C, crash, power loss) \
             leaves them corrupted.",
            streamed.join(", ")
        );
        for part in parts.iter_mut().filter(|part| part.in_file) {
            let file = &mut part.file;
            interrupt.start_overwrite_of(&part.path, || file.set_status(Status::Writing))?;
        }
    }
    Ok(streamed)
}

/// Reads back what the ticks left on the GPU of the parts held in RAM, and returns the GPU time
/// of all the parts.
fn read_back(parts: &mut [Part]) -> error::Result<Duration> {
    let mut gpu_time = Duration::ZERO;
    for part in parts {
        let resident = mem::replace(&mut part.resident, Resident::NONE);
        resident.finish(&part.processor, &mut part.nodes)?;
        gpu_time += part.processor.gpu_time();
    }
    Ok(gpu_time)
}

/// Makes the parts in the file tier whole after `ticks` ticks: they hold their nodes already,
/// and get the inboxes and the tick count.
fn complete_streamed(parts: &mut [Part], ticks: u64, interrupt: &Interrupt) -> error::Result<()> {
    for part in parts.iter_mut().filter(|part| part.in_file) {
        let shape = part.file.shape();
        let (processor, targets) = (&mut part.processor, &mut part.targets);
        let mut run = state_to_save(processor, targets, part.section_cap, ticks, shape);
        let file = &mut part.file;
        run.save_state(file)?;
        file.sync()?;
        interrupt.complete_file_of(&part.path, || file.set_status(Status::Complete))?;
    }
    Ok(())
}

/// Overwrites the files of the parts held in RAM with what `ticks` ticks reached, one after the
/// other. A run interrupted between two of them leaves the parts at different ticks, which the
/// next run refuses.
fn overwrite_held(parts: &mut [Part], ticks: u64, interrupt: &Interrupt) -> error::Result<()> {
    for part in parts.iter_mut().filter(|part| !part.in_file) {
        interrupt.note_existing_file(&part.path);
        let shape = part.file.shape();
        let (processor, targets) = (&mut part.processor, &mut part.targets);
        let mut run = state_to_save(processor, targets, part.section_cap, ticks, shape);
        let (plan, nodes, edges) = (&part.plan, &part.nodes, &part.edges);
        let changes = &part.changes;
        let steps = plan.chunk_count;
        overwrite::overwrite(&mut part.file, steps, part.low_disk, interrupt, |file| {
            let phase = Phase::Overwriting;
            let outcome =
                sections::write_sections(file, plan, phase, nodes, edges, changes, interrupt)?;
            if outcome == Outcome::Finished {
                run.save_state(file)?;
            }
            Ok(outcome)
        })?;
        part.edges_written += changes.count();
    }
    Ok(())
}

/// What `TickRun::save_state` needs of a part of `shape` whose `ticks` ticks have run: its
/// inboxes, read back from the GPU, its lists and the tick count.
fn state_to_save<'run, 'gpu>(
    processor: &'run mut ChunkProcessor<'gpu>,
    targets: &'run mut EdgeTargets,
    section_cap: u64,
    ticks: u64,
    shape: Shape,
) -> TickRun<'run, 'gpu> {
    TickRun {
        processor,
        targets,
        section_cap,
        ticks,
        delay: Duration::ZERO,
        inboxes: vec![0u8; size::to_usize(shape.inbox_section_bytes())],
        feeds: Feeds::default(),
        watch: None,
        edges_written: 0,
        dropped_edits: 0,
        outgrown: None,
    }
}
