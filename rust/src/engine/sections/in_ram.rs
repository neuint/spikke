//! Both sections of a file held in RAM: loaded chunk by chunk, and written back.

use std::ops::Range;

use crate::domain::edge_changes::EdgeChanges;
use crate::domain::plan::Plan;
use crate::engine::graph_file::GraphFile;
use crate::engine::sections::chunk::{self, ChunkBytes, Outcome};
use crate::engine::sections::slices::Transfer;
use crate::platform::error;
use crate::platform::interrupt::Interrupt;
use crate::platform::progress::{Phase, Progress};
use crate::platform::size;

/// Reads both sections of `file` into `nodes` and `edges` chunk by chunk, with a `loading` bar
/// that moves per slice, stopping between slices on Ctrl-C.
pub fn load_sections(
    file: &GraphFile,
    plan: &Plan,
    nodes: &mut [u8],
    edges: &mut [u8],
    interrupt: &Interrupt,
) -> error::Result<Outcome> {
    let shape = file.shape();
    let bar = Progress::start(Phase::Loading, shape.total_bytes());
    for (done, chunk) in (0..).zip(plan.chunks(shape)) {
        let bytes = ChunkBytes::new(shape, &chunk);
        let transfer = chunk::read_chunk(
            file,
            &bytes,
            &mut nodes[size::to_usize_range(&bytes.nodes)],
            &mut edges[size::to_usize_range(&bytes.edges)],
            Some(&bar),
            interrupt,
        )?;
        if transfer == Transfer::Stopped {
            return Ok(Outcome::Interrupted { chunks_done: done });
        }
    }
    bar.finish();
    Ok(Outcome::Finished)
}

/// Writes the node section and the edge records `changes` names to `file` chunk by chunk, with
/// a bar for `phase` that moves per slice. On Ctrl-C it stops before the next slice; once the
/// last slice is written it finishes, so a Ctrl-C at the very end doesn't discard a complete
/// file.
pub fn write_sections(
    file: &mut GraphFile,
    plan: &Plan,
    phase: Phase,
    nodes: &[u8],
    edges: &[u8],
    changes: &EdgeChanges,
    interrupt: &Interrupt,
) -> error::Result<Outcome> {
    let shape = file.shape();
    let bar = Progress::start(
        phase,
        shape.node_section_bytes() + changes.count() * shape.edge_bytes(),
    );
    for (done, chunk) in (0..).zip(plan.chunks(shape)) {
        let bytes = ChunkBytes::new(shape, &chunk);
        // The runs of this chunk only, by their index in it: never a list of the whole file's.
        let first = bytes.edge_records.start;
        let runs: Vec<Range<u64>> = changes
            .runs_in(bytes.edge_records.clone())
            .map(|run| run.start - first..run.end - first)
            .collect();
        let transfer = chunk::write_chunk(
            file,
            &bytes,
            &nodes[size::to_usize_range(&bytes.nodes)],
            &edges[size::to_usize_range(&bytes.edges)],
            &runs,
            Some(&bar),
            interrupt,
        )?;
        if transfer == Transfer::Stopped {
            return Ok(Outcome::Interrupted { chunks_done: done });
        }
        interrupt.chunk_done();
    }
    bar.finish();
    Ok(Outcome::Finished)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;

    use crate::domain::plan::Tier;
    use crate::engine::testing::{self, HEADER};
    use crate::platform::size;

    #[test]
    fn write_sections_writes_both_sections_of_every_chunk() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let shape = testing::shape();
        let mut file = GraphFile::create_new(
            &path,
            shape,
            crate::domain::synapse_target::heads_bytes(shape.nodes),
        )
        .expect("create");
        let plan = Plan {
            tier: Tier::Ram,
            chunk_nodes: 60,
            chunk_count: 17,
            view_capacity: 0,
        };
        let nodes = testing::pattern(shape.node_section_bytes(), 7);
        let edges = testing::pattern(shape.edge_section_bytes(), 11);
        let mut every_edge = EdgeChanges::new(shape.edge_count());
        every_edge.mark_all();

        let outcome = write_sections(
            &mut file,
            &plan,
            Phase::Writing,
            &nodes,
            &edges,
            &every_edge,
            &Interrupt::without_handler(),
        )
        .expect("write");

        assert_eq!(outcome, Outcome::Finished);
        let bytes = fs::read(&path).expect("read");
        let edge_offset = size::to_usize(shape.edge_section_offset());
        let inbox_offset = size::to_usize(shape.inbox_section_offset());
        assert!(
            bytes[HEADER..edge_offset] == nodes[..],
            "node section differs"
        );
        assert!(
            bytes[edge_offset..inbox_offset] == edges[..],
            "edge section differs"
        );
    }

    #[test]
    fn write_sections_writes_only_the_edges_that_changed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let shape = testing::shape();
        let mut file = GraphFile::create_new(
            &path,
            shape,
            crate::domain::synapse_target::heads_bytes(shape.nodes),
        )
        .expect("create");
        // Chunks of 60 nodes hold 180 edges each: the runs below cross chunk boundaries.
        let plan = Plan {
            tier: Tier::Ram,
            chunk_nodes: 60,
            chunk_count: 17,
            view_capacity: 0,
        };
        let nodes = testing::pattern(shape.node_section_bytes(), 7);
        let edges = testing::pattern(shape.edge_section_bytes(), 11);
        let mut changes = EdgeChanges::new(shape.edge_count());
        let changed: Vec<u64> = [0, 1, 179, 180, 181, 500, 2999, 3002]
            .into_iter()
            .chain(355..365)
            .collect();
        for &edge in &changed {
            changes.mark(edge);
        }

        let outcome = write_sections(
            &mut file,
            &plan,
            Phase::Writing,
            &nodes,
            &edges,
            &changes,
            &Interrupt::without_handler(),
        )
        .expect("write");

        assert_eq!(outcome, Outcome::Finished);
        let bytes = fs::read(&path).expect("read");
        let edge_offset = size::to_usize(shape.edge_section_offset());
        assert!(
            bytes[HEADER..edge_offset] == nodes[..],
            "node section differs"
        );
        let record = size::to_usize(shape.edge_bytes());
        let written = &bytes[edge_offset..size::to_usize(shape.inbox_section_offset())];
        for edge in 0..size::to_usize(shape.edge_count()) {
            let at = edge * record..(edge + 1) * record;
            if changed.contains(&(edge as u64)) {
                assert_eq!(written[at.clone()], edges[at], "edge {edge} was changed");
            } else {
                assert!(written[at].iter().all(|&b| b == 0), "edge {edge} wasn't");
            }
        }
    }
}
