//! One chunk of the node and edge sections: where its bytes are, reading it, and writing its
//! nodes and the edges that changed.

use std::ops::Range;

use crate::domain::edge_changes::EdgeChanges;
use crate::domain::format::{NODE_BYTES, Shape};
use crate::engine::graph_file::{GraphFile, Section};
use crate::engine::sections::slices::{self, IO_SLICE_BYTES, Transfer};
use crate::platform::error;
use crate::platform::interrupt::Interrupt;
use crate::platform::progress::Progress;
use crate::platform::size;

/// Node and edge byte offsets of one chunk within their sections.
pub struct ChunkBytes {
    pub nodes: Range<u64>,
    pub edges: Range<u64>,
    /// The chunk's edge records, by their index in the file.
    pub edge_records: Range<u64>,
    /// Bytes of one edge record.
    pub edge_bytes: u64,
}

impl ChunkBytes {
    pub fn new(shape: Shape, chunk: &Range<u64>) -> ChunkBytes {
        let edge_bytes_per_node = shape.edges_per_node * shape.edge_bytes();
        ChunkBytes {
            nodes: chunk.start * NODE_BYTES..chunk.end * NODE_BYTES,
            edges: chunk.start * edge_bytes_per_node..chunk.end * edge_bytes_per_node,
            edge_records: chunk.start * shape.edges_per_node..chunk.end * shape.edges_per_node,
            edge_bytes: shape.edge_bytes(),
        }
    }

    /// Every edge record of the chunk, by its index in the chunk.
    pub fn all_edges(&self) -> Range<u64> {
        0..self.edge_records.end - self.edge_records.start
    }

    pub fn byte_count(&self) -> u64 {
        (self.nodes.end - self.nodes.start) + (self.edges.end - self.edges.start)
    }
}

/// How a chunk loop ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Finished,
    /// Stopped on Ctrl-C after this many chunks of the loop were done.
    Interrupted {
        chunks_done: u64,
    },
}

/// Reads chunk `bytes` of both sections of `file` into `nodes` and `edges`, which hold exactly
/// the chunk's records, in slices of [`IO_SLICE_BYTES`].
pub fn read_chunk(
    file: &GraphFile,
    bytes: &ChunkBytes,
    nodes: &mut [u8],
    edges: &mut [u8],
    bar: Option<&Progress>,
    interrupt: &Interrupt,
) -> error::Result<Transfer> {
    let pieces = [
        (Section::Nodes, bytes.nodes.start, nodes),
        (Section::Edges, bytes.edges.start, edges),
    ];
    for (section, offset, buf) in pieces {
        let transfer =
            slices::read_slices(file, section, offset, buf, IO_SLICE_BYTES, bar, interrupt)?;
        if transfer == Transfer::Stopped {
            return Ok(Transfer::Stopped);
        }
    }
    Ok(Transfer::Complete)
}

/// Writes `nodes`, exactly the node records of chunk `bytes`, and of `edges`, its edge records,
/// those in `runs` (by their index in the chunk) to their sections of `file`, in slices of
/// [`IO_SLICE_BYTES`]. The one place every tier writes chunk data.
pub fn write_chunk(
    file: &mut GraphFile,
    bytes: &ChunkBytes,
    nodes: &[u8],
    edges: &[u8],
    runs: &[Range<u64>],
    bar: Option<&Progress>,
    interrupt: &Interrupt,
) -> error::Result<Transfer> {
    let record = bytes.edge_bytes;
    let mut pieces = vec![(Section::Nodes, bytes.nodes.start, nodes)];
    for run in runs {
        let within = size::to_usize(run.start * record)..size::to_usize(run.end * record);
        let offset = bytes.edges.start + run.start * record;
        pieces.push((Section::Edges, offset, &edges[within]));
    }
    for (section, offset, buf) in pieces {
        let transfer =
            slices::write_slices(file, section, offset, buf, IO_SLICE_BYTES, bar, interrupt)?;
        if transfer == Transfer::Stopped {
            return Ok(Transfer::Stopped);
        }
    }
    Ok(Transfer::Complete)
}

/// Writes the records of `edges` that `changes` names (by their index in `edges`) to the edge
/// section of `file`, where `edges` starts `at` bytes in: adjacent ones in one write, in slices
/// of [`IO_SLICE_BYTES`], and no other record, not even one between two runs. The runs are
/// found one at a time, so no list of them is held.
pub fn write_changed_edges(
    file: &mut GraphFile,
    at: u64,
    edges: &[u8],
    changes: &EdgeChanges,
) -> error::Result<()> {
    let record = file.shape().edge_bytes();
    for run in changes.runs_in(0..edges.len() as u64 / record) {
        let within = run.start * record..run.end * record;
        let mut offset = at + within.start;
        for slice in edges[size::to_usize_range(&within)].chunks(IO_SLICE_BYTES) {
            file.write_at(Section::Edges, offset, slice)?;
            offset += slice.len() as u64;
        }
    }
    Ok(())
}

/// Marks in `changes` the edges a tick changed in a chunk whose first edge record is `first`:
/// `changed` are their indices in the chunk.
pub fn mark_changed(changes: &mut EdgeChanges, first: u64, changed: &[u64]) {
    for &edge in changed {
        changes.mark(first + edge);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;

    use crate::engine::testing;
    use crate::platform::size;

    #[test]
    fn write_changed_edges_writes_only_those_records() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let shape = testing::shape();
        let mut file = GraphFile::create_new(
            &path,
            shape,
            crate::domain::synapse_target::heads_bytes(shape.nodes),
        )
        .expect("create");
        // The records of a chunk of 40 edges, from record 90 of the file on.
        let record = shape.edge_bytes();
        let edges = testing::pattern(40 * record, 5);
        let mut changes = EdgeChanges::new(40);
        let changed: Vec<u64> = [0, 1, 2, 7, 39].into_iter().chain(20..30).collect();
        for &edge in &changed {
            changes.mark(edge);
        }
        write_changed_edges(&mut file, 90 * record, &edges, &changes).expect("write");

        let bytes = fs::read(&path).expect("read");
        let section = &bytes[size::to_usize(shape.edge_section_offset())..];
        let record = size::to_usize(record);
        for edge in 0..size::to_usize(shape.edge_count()) {
            let at = edge * record..(edge + 1) * record;
            match (edge as u64).checked_sub(90) {
                Some(own) if changed.contains(&own) => {
                    let own = size::to_usize(own);
                    assert_eq!(section[at], edges[own * record..(own + 1) * record]);
                }
                _ => assert!(section[at].iter().all(|&b| b == 0), "edge {edge} wasn't"),
            }
        }
    }
}
