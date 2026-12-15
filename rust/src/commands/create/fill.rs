//! Filling the records of a new file: in RAM and then written (`gpu` and `ram` tiers), or
//! chunk by chunk into the file (`file` tier).

use std::path::Path;

use crate::commands::create::new_file;
use crate::domain::edge_changes::EdgeChanges;
use crate::domain::format::{Shape, Status};
use crate::domain::plan::Plan;
use crate::domain::synapse_target::SynapseTargets;
use crate::engine::chunk_processor::ChunkProcessor;
use crate::engine::graph_file::GraphFile;
use crate::engine::sections::{self, ChunkBytes, Outcome, Transfer};
use crate::platform::error;
use crate::platform::interrupt::Interrupt;
use crate::platform::progress::{Phase, Progress};
use crate::platform::size;

/// GPU and RAM tiers: fills the sections in RAM, then writes them to a new `out`, with the
/// `synapseTarget` section `targets`.
pub(super) fn create_from_ram(
    processor: &mut ChunkProcessor,
    shape: Shape,
    plan: &Plan,
    targets: &SynapseTargets,
    out: &Path,
    interrupt: &Interrupt,
) -> error::Result<()> {
    let mut nodes = vec![0u8; size::to_usize(shape.node_section_bytes())];
    let mut edges = vec![0u8; size::to_usize(shape.edge_section_bytes())];
    let outcome = create_in_ram(processor, shape, plan, &mut nodes, &mut edges, interrupt)?;
    if outcome != Outcome::Finished {
        return Err("interrupted: nothing was written".into());
    }
    let mut file = interrupt.create_file(out, || {
        GraphFile::create_new(out, shape, targets.used_bytes())
    })?;
    let mut every_edge = EdgeChanges::new(shape.edge_count());
    every_edge.mark_all();
    new_file::remove_on_error(out, || {
        sections::write_targets(&mut file, targets, interrupt)?;
        let outcome = sections::write_sections(
            &mut file,
            plan,
            Phase::Writing,
            &nodes,
            &edges,
            &every_edge,
            interrupt,
        )?;
        if outcome != Outcome::Finished {
            return Err(format!("interrupted: {} was not created", out.display()).into());
        }
        file.sync()?;
        interrupt.complete_file(|| file.set_status(Status::Complete))
    })
}

/// File tier: creates `out` at full size, with the `synapseTarget` section `targets`, and writes
/// each chunk as the GPU fills it.
pub(super) fn create_in_file(
    processor: &mut ChunkProcessor,
    shape: Shape,
    plan: &Plan,
    targets: &SynapseTargets,
    out: &Path,
    interrupt: &Interrupt,
) -> error::Result<()> {
    let mut file = interrupt.create_file(out, || {
        GraphFile::create_new(out, shape, targets.used_bytes())
    })?;
    new_file::remove_on_error(out, || {
        sections::write_targets(&mut file, targets, interrupt)?;
        let outcome = create_chunks_in_file(processor, &mut file, plan, interrupt)?;
        if outcome != Outcome::Finished {
            return Err(format!("interrupted: {} was not created", out.display()).into());
        }
        file.sync()?;
        interrupt.complete_file(|| file.set_status(Status::Complete))
    })
}

/// Fills every chunk of sections held in RAM with new records, with a `processing` bar.
fn create_in_ram(
    processor: &mut ChunkProcessor,
    shape: Shape,
    plan: &Plan,
    nodes: &mut [u8],
    edges: &mut [u8],
    interrupt: &Interrupt,
) -> error::Result<Outcome> {
    let bar = Progress::start(Phase::Processing, shape.total_bytes());
    for (done, chunk) in (1..).zip(plan.chunks(shape)) {
        let bytes = ChunkBytes::new(shape, &chunk);
        processor.create(
            chunk.start,
            &mut nodes[size::to_usize_range(&bytes.nodes)],
            &mut edges[size::to_usize_range(&bytes.edges)],
        )?;
        bar.advance(bytes.byte_count());
        interrupt.chunk_done();
        if interrupt.is_set() {
            return Ok(Outcome::Interrupted { chunks_done: done });
        }
    }
    bar.finish();
    Ok(Outcome::Finished)
}

/// Fills and writes every chunk of the new `file`, with one bar counting bytes written per
/// slice. On Ctrl-C it stops before the next slice; once the last slice is written it finishes.
fn create_chunks_in_file(
    processor: &mut ChunkProcessor,
    file: &mut GraphFile,
    plan: &Plan,
    interrupt: &Interrupt,
) -> error::Result<Outcome> {
    let shape = file.shape();
    let bar = Progress::start(Phase::Writing, shape.total_bytes());
    let mut nodes: Vec<u8> = Vec::new();
    let mut edges: Vec<u8> = Vec::new();
    for (done, chunk) in (0..).zip(plan.chunks(shape)) {
        let bytes = ChunkBytes::new(shape, &chunk);
        nodes.resize(size::to_usize_range(&bytes.nodes).len(), 0);
        edges.resize(size::to_usize_range(&bytes.edges).len(), 0);
        if interrupt.is_set() {
            return Ok(Outcome::Interrupted { chunks_done: done });
        }
        processor.create(chunk.start, &mut nodes, &mut edges)?;
        let every = [bytes.all_edges()];
        let written =
            sections::write_chunk(file, &bytes, &nodes, &edges, &every, Some(&bar), interrupt)?;
        if written == Transfer::Stopped {
            return Ok(Outcome::Interrupted { chunks_done: done });
        }
        interrupt.chunk_done();
    }
    bar.finish();
    Ok(Outcome::Finished)
}
