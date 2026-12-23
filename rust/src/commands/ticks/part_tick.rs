//! One tick of every part of a network, before its barrier.

use crate::commands::ticks::in_ram;
use crate::commands::ticks::part::Part;
use crate::commands::ticks::tick_run::Feeds;
use crate::domain::edge_target::{Connect, OwnMove};
use crate::domain::edit::Edit;
use crate::domain::format::Shape;
use crate::engine::chunk_processor::{OUTPUT_BYTES, Sent};
use crate::engine::sections::{self, ChunkBytes};
use crate::engine::socket_io::SocketIo;
use crate::engine::watch::Watch;
use crate::platform::error;
use crate::platform::interrupt::Interrupt;
use crate::platform::progress::Progress;
use crate::platform::size;

/// What a tick of every part left for the barrier.
pub(super) struct Results {
    /// What the edges sent to nodes of other parts.
    pub(super) sent: Vec<Sent>,
    /// The edits of edges the nodes asked for.
    pub(super) edits: Vec<Edit>,
    /// The edges whose own result leads elsewhere.
    pub(super) moved: Vec<OwnMove>,
    /// The edges the nodes asked to add.
    pub(super) connects: Vec<Connect>,
}

/// Adds what the socket's clients sent since the tick before to what the nodes read in the tick
/// about to run: a signal is read by the next tick that starts, also one sent in the wait before
/// it, and no file ever holds one.
fn take_live(parts: &mut [Part], shapes: &[Shape], feeds: &Feeds) -> error::Result<()> {
    let live = feeds.take_live();
    if live.is_empty() {
        return Ok(());
    }
    for (part, &shape) in parts.iter_mut().zip(shapes) {
        part.processor
            .deliver_before_tick(&SocketIo::incoming(&live, shape))?;
    }
    Ok(())
}

/// Runs the current tick of every part, which reads what the socket's clients sent, and records
/// it. Returns what the tick left for the barrier and, for each part, whether its outputs were
/// read back.
pub(super) fn run_tick(
    parts: &mut [Part],
    shapes: &[Shape],
    watches: &[Watch],
    feeds: &mut Feeds,
    bar: &Progress,
    interrupt: &Interrupt,
) -> error::Result<(Results, Vec<bool>)> {
    let mut results = Results {
        sent: Vec::new(),
        edits: Vec::new(),
        moved: Vec::new(),
        connects: Vec::new(),
    };
    let mut kept: Vec<bool> = Vec::new();
    take_live(parts, shapes, feeds)?;
    let reading_outputs = feeds.wants_outputs();
    // The parts are in the order of their nodes, and so are the frames of a recording.
    for ((part, &shape), watch) in parts.iter_mut().zip(shapes).zip(watches) {
        if part.in_file {
            tick_part_in_file(part, shape, feeds, bar, interrupt)?;
            kept.push(false);
        } else {
            // The outputs are read back for a recording or the socket, or while the monitor
            // looks.
            let keep = reading_outputs || watch.is_watched();
            kept.push(keep);
            tick_part_in_ram(part, shape, keep, feeds, bar, interrupt)?;
        }
        results.sent.append(&mut part.processor.take_sent());
        results.edits.append(&mut part.processor.take_edits());
        results
            .moved
            .append(&mut part.processor.take_destinations());
        results.connects.append(&mut part.processor.take_connects());
    }
    if let Some(recorder) = &mut feeds.recorder {
        recorder.end_tick()?;
    }
    if let Some(recorder) = &mut feeds.outputs {
        recorder.end_tick()?;
    }
    Ok((results, kept))
}

/// Runs the current tick over a part held in RAM, and records its nodes and, when they are kept
/// (`keep`: read back from the GPU), its outputs.
fn tick_part_in_ram(
    part: &mut Part,
    shape: Shape,
    keep: bool,
    feeds: &mut Feeds,
    bar: &Progress,
    interrupt: &Interrupt,
) -> error::Result<()> {
    let room = if keep {
        part.outputs.as_deref_mut()
    } else {
        None
    };
    in_ram::tick_once_in_ram(
        &mut part.processor,
        &part.plan,
        &mut part.nodes,
        &mut part.edges,
        &part.targets,
        &mut part.changes,
        room,
        bar,
        interrupt,
    )?;
    if let Some(recorder) = &mut feeds.recorder {
        if part.plan.chunk_count == 1 {
            part.processor.read_nodes(&mut part.nodes)?;
        }
        recorder.records(shape.first_node, &part.nodes)?;
    }
    if feeds.wants_outputs()
        && let Some(outputs) = &part.outputs
    {
        feeds.record_outputs(shape.first_node, outputs)?;
    }
    Ok(())
}

/// Runs the current tick over a part that stays in its file: each chunk is read, run, and its
/// nodes and the edges the tick changed written back. A Ctrl-C doesn't stop it: the file is
/// whole only between two ticks.
fn tick_part_in_file(
    part: &mut Part,
    shape: Shape,
    feeds: &mut Feeds,
    bar: &Progress,
    interrupt: &Interrupt,
) -> error::Result<()> {
    let never = Interrupt::without_handler();
    for chunk in part.plan.chunks(shape) {
        let bytes = ChunkBytes::new(shape, &chunk);
        let edges = &mut part.edges;
        part.nodes
            .resize(size::to_usize_range(&bytes.nodes).len(), 0);
        edges.resize(size::to_usize_range(&bytes.edges).len(), 0);
        sections::read_chunk(&part.file, &bytes, &mut part.nodes, edges, None, &never)?;
        let changed =
            part.processor
                .tick_chunk(chunk.start, &mut part.nodes, edges, &part.targets)?;
        let changes = &mut part.changes;
        sections::mark_changed(changes, 0, &changed);
        let runs = changes.runs();
        sections::write_chunk(
            &mut part.file,
            &bytes,
            &part.nodes,
            edges,
            &runs,
            None,
            &never,
        )?;
        part.edges_written += changes.count();
        changes.clear();
        bar.advance(bytes.byte_count());
        if let Some(recorder) = &mut feeds.recorder {
            recorder.records(shape.first_node + chunk.start, &part.nodes)?;
        }
        if feeds.wants_outputs()
            && let Some(outputs) = &mut part.outputs
        {
            outputs.resize(size::to_usize((chunk.end - chunk.start) * OUTPUT_BYTES), 0);
            part.processor.read_outputs(outputs)?;
            feeds.record_outputs(shape.first_node + chunk.start, outputs)?;
        }
        interrupt.chunk_done();
    }
    Ok(())
}
