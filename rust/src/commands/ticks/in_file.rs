//! The ticks of a file that stays on disk (`file` tier): every chunk read, run and written
//! back in every tick.

use crate::commands::ticks::tick_run::TickRun;
use crate::domain::edge_changes::EdgeChanges;
use crate::domain::plan::Plan;
use crate::engine::barrier;
use crate::engine::chunk_processor::OUTPUT_BYTES;
use crate::engine::graph_file::GraphFile;
use crate::engine::report;
use crate::engine::sections::{self, ChunkBytes, Outcome};
use crate::engine::watch::Phase as RunPhase;
use crate::platform::error;
use crate::platform::interrupt::Interrupt;
use crate::platform::pause;
use crate::platform::progress::{Phase, Progress};
use crate::platform::size;

/// Runs the ticks over `file`, each after the wait of `run.delay`: in every tick each chunk is
/// read, run, and its nodes and the edges the tick changed written back, with one bar counting
/// the bytes of the chunks done. A Ctrl-C ends the run with the tick it came in, or with the
/// tick whose wait it came in.
pub(super) fn tick_in_file(
    run: &mut TickRun,
    file: &mut GraphFile,
    plan: &Plan,
    interrupt: &Interrupt,
) -> error::Result<Outcome> {
    let shape = file.shape();
    let bar = Progress::start(
        Phase::Overwriting,
        shape.total_bytes().saturating_mul(run.ticks),
    );
    let mut nodes: Vec<u8> = Vec::new();
    let mut edges: Vec<u8> = Vec::new();
    let mut outputs: Vec<u8> = Vec::new();
    let mut changes = EdgeChanges::new(plan.chunk_nodes * shape.edges_per_node);
    // The file is whole only between two ticks, so a Ctrl-C doesn't stop a chunk's read or
    // write: the run ends with the tick it came in. The flag stays set, so one more Ctrl-C
    // quits at once and reports the file as it then is.
    let never = Interrupt::without_handler();
    let mut done = 0u64;
    while done < run.ticks {
        // The wait before the tick (`--delay`), which a Ctrl-C ends: the tick then runs, and
        // the run ends with it.
        pause::wait(run.delay, || Ok(interrupt.is_set()))?;
        for chunk in plan.chunks(shape) {
            let bytes = ChunkBytes::new(shape, &chunk);
            nodes.resize(size::to_usize_range(&bytes.nodes).len(), 0);
            edges.resize(size::to_usize_range(&bytes.edges).len(), 0);
            sections::read_chunk(file, &bytes, &mut nodes, &mut edges, None, &never)?;
            let changed =
                run.processor
                    .tick_chunk(chunk.start, &mut nodes, &mut edges, run.targets)?;
            // A part run alone: what it sends to the others has nowhere to go.
            drop(run.processor.take_sent());
            sections::mark_changed(&mut changes, 0, &changed);
            let runs = changes.runs();
            sections::write_chunk(file, &bytes, &nodes, &edges, &runs, None, &never)?;
            run.edges_written += changes.count();
            changes.clear();
            bar.advance(bytes.byte_count());
            if let Some(recorder) = &mut run.feeds.recorder {
                recorder.records(shape.first_node + chunk.start, &nodes)?;
            }
            if let Some(recorder) = &mut run.feeds.outputs {
                outputs.resize(size::to_usize((chunk.end - chunk.start) * OUTPUT_BYTES), 0);
                run.processor.read_outputs(&mut outputs)?;
                recorder.records(shape.first_node + chunk.start, &outputs)?;
            }
            interrupt.chunk_done();
        }
        // Every chunk has run the tick: the edits go into the file, of a part run alone only
        // those of its own edges, and the edges to add only those that lead into it.
        let (edits, moved) = (
            run.processor.take_edits(),
            run.processor.take_destinations(),
        );
        let connects = run.processor.take_connects();
        let barrier = barrier::route_barrier(edits, moved, connects, &[shape])?;
        run.dropped_edits += barrier.dropped;
        run.edges_written += barrier::apply_edits_in_file(file, &barrier.edits[0])?;
        // The file is whole only between two ticks: what the lists changed goes in with the tick.
        let moved = barrier::move_lists(
            run.processor,
            run.targets,
            run.section_cap,
            &barrier.destinations,
            &barrier.connects[0],
        )?;
        sections::write_list_changes(file, run.targets, &moved.written)?;
        if let Some(recorder) = &mut run.feeds.recorder {
            recorder.end_tick()?;
        }
        if let Some(recorder) = &mut run.feeds.outputs {
            recorder.end_tick()?;
        }
        done += 1;
        let ctrl_c = interrupt.is_set();
        run.outgrown = moved.outgrown.filter(|_| done < run.ticks);
        let stop = ctrl_c || run.outgrown.is_some();
        if !stop && done < run.ticks {
            run.feeds.deliver_next(run.processor, shape)?;
        }
        run.processor.end_tick()?;
        if let Some(watch) = run.watch {
            watch.at(run.processor.tick(), RunPhase::Computing);
        }
        if ctrl_c {
            report::announce_stop(run.processor.tick());
        }
        if stop {
            break;
        }
    }
    run.ticks = done;
    bar.finish();
    Ok(Outcome::Finished)
}
