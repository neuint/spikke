//! The ticks of a file held in RAM (`gpu` and `ram` tiers).

use crate::commands::ticks::tick_run::TickRun;
use crate::domain::edge_changes::EdgeChanges;
use crate::domain::edge_target::EdgeTargets;
use crate::domain::format::Shape;
use crate::domain::plan::Plan;
use crate::engine::barrier;
use crate::engine::chunk_processor::{ChunkProcessor, OUTPUT_BYTES};
use crate::engine::report;
use crate::engine::sections::{self, ChunkBytes};
use crate::engine::watch::{Phase as RunPhase, View, Watch};
use crate::platform::error;
use crate::platform::interrupt::Interrupt;
use crate::platform::pause;
use crate::platform::progress::{Phase, Progress};
use crate::platform::size;

/// A graph that is one chunk stays on the GPU from the first tick of a run to the last: this is
/// its upload before the first tick, with the view of its lists (a barrier that changes them
/// uploads it again: [`move_lists`]), and its read-back after the last. A graph of several chunks
/// is streamed through the GPU in every tick, and needs neither.
pub(super) struct Resident {
    /// Whether the graph is one chunk, uploaded before the first tick.
    on_gpu: bool,
}

impl Resident {
    /// A graph that is streamed, or not started yet.
    pub(super) const NONE: Resident = Resident { on_gpu: false };

    pub(super) fn start(
        processor: &mut ChunkProcessor,
        plan: &Plan,
        nodes: &[u8],
        edges: &[u8],
        targets: &EdgeTargets,
    ) -> error::Result<Resident> {
        if plan.chunk_count != 1 {
            return Ok(Resident::NONE);
        }
        processor.upload(0, nodes, edges)?;
        barrier::upload_lists(processor, targets)?;
        Ok(Resident { on_gpu: true })
    }

    /// Copies the nodes back after the last tick.
    pub(super) fn finish(self, processor: &ChunkProcessor, nodes: &mut [u8]) -> error::Result<()> {
        if !self.on_gpu {
            return Ok(());
        }
        processor.read_nodes(nodes)
    }
}

/// Runs the current tick over sections held in RAM (see [`Resident`]), advancing `bar`. It
/// doesn't end the tick: the caller does, once every signal of the tick is where it belongs.
/// The edge records the tick changes are copied into `edges`, also of a file that stays on
/// the GPU, and marked in `changes`. A streamed chunk takes the view of its lists in `targets`
/// with its records. `outputs`, when given, gets the output of every node of the file in this
/// tick. A Ctrl-C doesn't stop it: half a tick is of no use, and no file is touched here.
#[expect(
    clippy::too_many_arguments,
    reason = "the records, their lists and changes, and the outputs of one tick"
)]
pub(super) fn tick_once_in_ram(
    processor: &mut ChunkProcessor,
    plan: &Plan,
    nodes: &mut [u8],
    edges: &mut [u8],
    targets: &EdgeTargets,
    changes: &mut EdgeChanges,
    mut outputs: Option<&mut [u8]>,
    bar: &Progress,
    interrupt: &Interrupt,
) -> error::Result<()> {
    let shape = processor.shape();
    if plan.chunk_count == 1 {
        let changed = processor.run_tick(edges)?;
        sections::mark_changed(changes, 0, &changed);
        if let Some(outputs) = outputs {
            processor.read_outputs(outputs)?;
        }
        bar.advance(shape.total_bytes());
        interrupt.chunk_done();
        return Ok(());
    }
    for chunk in plan.chunks(shape) {
        let bytes = ChunkBytes::new(shape, &chunk);
        let nodes = &mut nodes[size::to_usize_range(&bytes.nodes)];
        let edges = &mut edges[size::to_usize_range(&bytes.edges)];
        let changed = processor.tick_chunk(chunk.start, nodes, edges, targets)?;
        sections::mark_changed(changes, bytes.edge_records.start, &changed);
        if let Some(outputs) = &mut outputs {
            let room = size::to_usize(chunk.start * OUTPUT_BYTES)
                ..size::to_usize(chunk.end * OUTPUT_BYTES);
            processor.read_outputs(&mut outputs[room])?;
        }
        bar.advance(bytes.byte_count());
        interrupt.chunk_done();
    }
    Ok(())
}

/// Between two ticks of sections held in RAM: makes the view of the file for the monitor, if
/// it asked for one (see `engine/watch`). `outputs` is room for the outputs of the tick before, if
/// they were kept: in `outputs` itself, or for a file of one chunk on the GPU. The edges in RAM
/// are always current: every tick copies back those it changed.
pub(super) fn show(
    watch: Option<&Watch>,
    processor: &ChunkProcessor,
    plan: &Plan,
    nodes: &mut [u8],
    edges: &[u8],
    outputs: Option<&mut [u8]>,
) -> error::Result<()> {
    let Some(watch) = watch else {
        return Ok(());
    };
    let tick = processor.tick();
    watch.at(tick, RunPhase::Computing);
    watch.between_ticks(tick, || {
        let resident = plan.chunk_count == 1;
        if resident {
            processor.read_nodes(nodes)?;
        }
        let outputs = match outputs {
            Some(outputs) => {
                if resident {
                    processor.read_outputs(outputs)?;
                }
                Some(outputs.to_vec())
            }
            None => None,
        };
        let mut inboxes = vec![0u8; size::to_usize(processor.shape().inbox_section_bytes())];
        processor.read_inboxes(&mut inboxes)?;
        Ok(View {
            tick,
            nodes: nodes.to_vec(),
            edges: edges.to_vec(),
            inboxes,
            outputs,
        })
    })
}

/// Runs the ticks over sections held in RAM, each after the wait of `run.delay`, with a
/// `processing` bar. A Ctrl-C ends the run at the end of the tick it came in, or of the tick
/// whose wait it came in: `run.ticks` becomes the ticks that ran.
pub(super) fn tick_in_ram(
    run: &mut TickRun,
    shape: Shape,
    plan: &Plan,
    nodes: &mut [u8],
    edges: &mut [u8],
    changes: &mut EdgeChanges,
    interrupt: &Interrupt,
) -> error::Result<()> {
    let processor = &mut *run.processor;
    let bar = Progress::start(
        Phase::Processing,
        shape.total_bytes().saturating_mul(run.ticks),
    );
    let resident = Resident::start(processor, plan, nodes, edges, run.targets)?;
    let recording = run.feeds.outputs.is_some();
    let mut outputs = match (run.feeds.output_room(shape.nodes), run.watch) {
        (None, Some(_)) => Some(vec![0u8; size::to_usize(shape.nodes * OUTPUT_BYTES)]),
        (room, _) => room,
    };
    show(run.watch, processor, plan, nodes, edges, None)?;
    let mut done = 0u64;
    // Whether the outputs of the tick before can be shown: read back, or still on the GPU.
    let mut with_outputs = false;
    while done < run.ticks {
        // The wait before the tick (`--delay`): the monitor is shown the records meanwhile, and
        // a Ctrl-C ends the wait, and the run with this tick.
        pause::wait(run.delay, || {
            let last = outputs.as_deref_mut().filter(|_| with_outputs);
            show(run.watch, processor, plan, nodes, edges, last)?;
            Ok(interrupt.is_set())
        })?;
        // The outputs of a tick are read back for a recording, or while the monitor looks.
        let kept = recording || run.watch.is_some_and(Watch::is_watched);
        let room = if kept { outputs.as_deref_mut() } else { None };
        tick_once_in_ram(
            processor,
            plan,
            nodes,
            edges,
            run.targets,
            changes,
            room,
            &bar,
            interrupt,
        )?;
        // A part run alone: what it sends to the others has nowhere to go, and nor have its
        // edits of their edges or the edges it asks to add to them.
        drop(processor.take_sent());
        let (edits, moved) = (processor.take_edits(), processor.take_destinations());
        let barrier = barrier::route_barrier(edits, moved, processor.take_connects(), &[shape])?;
        run.dropped_edits += barrier.dropped;
        let records = barrier::apply_edits_in_ram(shape, edges, changes, &barrier.edits[0]);
        if plan.chunk_count == 1 {
            processor.write_edges(edges, &records)?;
        }
        let moved = barrier::move_lists(
            processor,
            run.targets,
            run.section_cap,
            &barrier.destinations,
            &barrier.connects[0],
        )?;
        if let Some(recorder) = &mut run.feeds.recorder {
            if plan.chunk_count == 1 {
                processor.read_nodes(nodes)?;
            }
            recorder.records(shape.first_node, nodes)?;
            recorder.end_tick()?;
        }
        if let (Some(recorder), Some(outputs)) = (&mut run.feeds.outputs, &outputs) {
            recorder.records(shape.first_node, outputs)?;
            recorder.end_tick()?;
        }
        done += 1;
        let ctrl_c = interrupt.take_stop();
        run.outgrown = moved.outgrown.filter(|_| done < run.ticks);
        let stop = ctrl_c || run.outgrown.is_some();
        if !stop && done < run.ticks {
            run.feeds.deliver_next(processor, shape)?;
        }
        processor.end_tick()?;
        // One chunk leaves its outputs on the GPU, where a view finds them.
        with_outputs = kept || plan.chunk_count == 1;
        let last = outputs.as_deref_mut().filter(|_| with_outputs);
        show(run.watch, processor, plan, nodes, edges, last)?;
        if ctrl_c {
            report::announce_stop(processor.tick());
        }
        if stop {
            break;
        }
    }
    run.ticks = done;
    resident.finish(processor, nodes)?;
    bar.finish();
    Ok(())
}
