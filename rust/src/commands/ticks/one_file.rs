//! The command for one file: checks, the plan, then the ticks in RAM or in the file.

use std::path::Path;
use std::time::{Duration, Instant};

use crate::commands::ticks::in_file;
use crate::commands::ticks::overwrite;
use crate::commands::ticks::tick_run::{Feeds, TickRun};
use crate::domain::edge_target::{EdgeTargets, ListSizes};
use crate::domain::format::{Shape, Shard};
use crate::domain::model::Model;
use crate::domain::plan::{self, Asks, KeptLists, Plan, Tier};
use crate::engine::barrier::{self, Outgrown};
use crate::engine::chunk_processor::ChunkProcessor;
use crate::engine::graph_file::{GraphFile, Section};
use crate::engine::options::Options;
use crate::engine::planning::{self, Setup};
use crate::engine::report;
use crate::engine::sections::{self, IO_SLICE_BYTES, Outcome, Transfer};
use crate::engine::watch::{self, Watch};
use crate::platform::error;
use crate::platform::gpu::Gpu;
use crate::platform::interrupt::Interrupt;
use crate::platform::progress;
use crate::platform::size;

/// Runs `ticks` ticks of the existing graph file at `path` and overwrites it (spec "Run flow" 3
/// and 4).
pub fn run_ticks(path: &Path, ticks: u64, options: &Options) -> error::Result<()> {
    // A damaged header is reported before a missing write permission, and both before any GPU
    // work; opening for writing here leaves a read-only file untouched.
    let shape = GraphFile::check_readable(path)?;
    let mut file = GraphFile::open(path)?;
    let model = planning::load_model_of(path, shape, options)?;
    warn_if_part_alone(path, shape);
    let first_tick = file.tick();
    first_tick.checked_add(ticks).ok_or_else(|| {
        let shown = path.display();
        format!("{shown} is at tick {first_tick}: {ticks} more don't fit the counter")
    })?;
    let interrupt = Interrupt::install()?;
    interrupt.note_existing_file(path);
    let gpu = Gpu::try_new(options.adapter.as_deref())?;
    let (setup, kept, mut targets) = plan_from_lists(path, &file, gpu, model, options, &interrupt)?;
    setup.print(path, shape, options, first_tick);
    let low_disk = planning::check_disk_to_overwrite(path, file.file_len(), &kept, options)?;

    let start = Instant::now();
    let plan = &setup.plan;
    let mut processor = ChunkProcessor::try_new(
        &setup.gpu,
        shape,
        plan.chunk_nodes,
        plan.view_capacity,
        &setup.model,
        first_tick,
    )?;
    let (inboxes, feeds) = load_inboxes(path, &file, &mut processor, ticks, options, &interrupt)?;
    // The monitor of this machine is answered while the run holds the file.
    let adapter = setup.gpu.describe();
    let watch = Watch::open(
        path,
        shape,
        plan.tier,
        adapter,
        first_tick,
        first_tick + ticks,
    );
    let mut run = TickRun {
        processor: &mut processor,
        targets: &mut targets,
        section_cap: setup.section_cap,
        ticks,
        delay: options.delay.unwrap_or_default(),
        inboxes,
        feeds,
        watch: Some(&watch),
        edges_written: 0,
        dropped_edits: 0,
        outgrown: None,
    };
    watch::serving(&[&watch], || {
        tick_and_overwrite(&mut run, &mut file, plan, low_disk, &interrupt)
    })?;
    run.feeds.finish()?;
    let ended = Ended {
        asked: ticks,
        ticks: run.ticks,
        edges_written: run.edges_written,
        dropped_edits: run.dropped_edits,
        outgrown: run.outgrown.take(),
    };
    ended.report(
        path,
        shape,
        first_tick,
        start.elapsed(),
        processor.gpu_time(),
    )
}

/// Warns that the file at `path` is a part of a network and runs alone.
fn warn_if_part_alone(path: &Path, shape: Shape) {
    if shape.shard != Shard::WHOLE {
        eprintln!(
            "WARNING: {} is part {} of a network and runs alone: what it sends to the other \
             parts is lost, and the other parts' incoming lists stop matching its edges that \
             move. Name every part to run them together.",
            path.display(),
            shape.shard
        );
    }
}

/// Reads the lists of `file`, at `path`, and plans its run from them: the lists stay whole in RAM
/// for the run, and the GPU holds the view of a chunk's. A section past the RAM budget is
/// refused by its length, before it is read.
fn plan_from_lists(
    path: &Path,
    file: &GraphFile,
    gpu: Gpu,
    model: Model,
    options: &Options,
    interrupt: &Interrupt,
) -> error::Result<(Setup, KeptLists, EdgeTargets)> {
    let shape = file.shape();
    let kept = KeptLists {
        section: file.targets_len(),
        shape,
        barrier: plan::Barrier::of_file(shape, Asks::from(&model)),
    };
    planning::check_lists_fit_ram(&[kept], &gpu.plan_limits(), options)?;
    let Some(targets) = sections::read_targets(file, kept.bound(), interrupt)? else {
        return Err(format!("interrupted: {} unchanged", path.display()).into());
    };
    let lists = ListSizes::from(&targets);
    let setup = Setup::try_new(gpu, shape, model, &lists, &kept.barrier, options)?;
    drop(lists);
    Ok((setup, kept, targets))
}

/// Reads what the nodes of `file`, at `path`, were sent in the last tick of the run before, adds
/// the inputs of the first of the `ticks` to run, and gives the GPU both inbox buffers. Returns
/// the inboxes with the feeds of the run.
fn load_inboxes(
    path: &Path,
    file: &GraphFile,
    processor: &mut ChunkProcessor,
    ticks: u64,
    options: &Options,
    interrupt: &Interrupt,
) -> error::Result<(Vec<u8>, Feeds)> {
    let (shape, first_tick) = (file.shape(), file.tick());
    let mut inboxes = vec![0u8; size::to_usize(shape.inbox_section_bytes())];
    let loaded = sections::read_slices(
        file,
        Section::Inboxes,
        0,
        &mut inboxes,
        IO_SLICE_BYTES,
        None,
        interrupt,
    )?;
    if loaded == Transfer::Stopped {
        return Err(format!("interrupted: {} unchanged", path.display()).into());
    }
    let held = shape.first_node..shape.first_node + shape.nodes;
    let feeds = Feeds::open(options, shape, held, first_tick, ticks)?;
    if let Some(inputs) = &feeds.inputs {
        inputs.add_to_inboxes(first_tick, shape, &mut inboxes);
    }
    processor.set_inboxes(&inboxes)?;
    Ok((inboxes, feeds))
}

/// Runs the ticks of `run` and overwrites `file` with what they reach: from RAM once they have
/// run (the `gpu` and `ram` tiers), or a chunk at a time in every tick (the `file` tier).
fn tick_and_overwrite(
    run: &mut TickRun,
    file: &mut GraphFile,
    plan: &Plan,
    low_disk: bool,
    interrupt: &Interrupt,
) -> error::Result<()> {
    match plan.tier {
        Tier::Gpu | Tier::Ram => {
            overwrite::overwrite_from_ram(run, file, plan, low_disk, interrupt)
        }
        Tier::File => {
            let steps = plan.chunk_count.saturating_mul(run.ticks);
            overwrite::overwrite(file, steps, low_disk, interrupt, |file| {
                let outcome = in_file::tick_in_file(run, file, plan, interrupt)?;
                if outcome == Outcome::Finished {
                    run.save_state(file)?;
                }
                Ok(outcome)
            })
        }
    }
}

/// How the run of one file ended.
struct Ended {
    /// The ticks asked for.
    asked: u64,
    /// The ticks that ran: fewer after a Ctrl-C, which ends the run at the end of the tick it
    /// came in, and when the lists outgrew their room.
    ticks: u64,
    edges_written: u64,
    dropped_edits: u64,
    outgrown: Option<Outgrown>,
}

impl Ended {
    /// Prints what the run of the file at `path` did in `took`, and fails when its lists outgrew
    /// their room.
    fn report(
        self,
        path: &Path,
        shape: Shape,
        first_tick: u64,
        took: Duration,
        gpu_time: Duration,
    ) -> error::Result<()> {
        let (ticks, asked) = (self.ticks, self.asked);
        let last_tick = first_tick + ticks;
        if ticks < asked && self.outgrown.is_none() {
            println!("stopped by Ctrl-C after {ticks} of {asked} ticks");
        }
        println!(
            "done: {} overwritten in {}: {ticks} ticks, now at tick {last_tick}, all {} nodes \
             processed, {} edge record(s) written (GPU time {})",
            path.display(),
            progress::human_duration(took),
            shape.nodes,
            self.edges_written,
            progress::human_duration(gpu_time)
        );
        report::print_dropped(self.dropped_edits);
        if let Some(why) = self.outgrown {
            return Err(barrier::outgrown(last_tick, &why).into());
        }
        Ok(())
    }
}
