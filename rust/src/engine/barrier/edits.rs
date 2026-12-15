//! Applying the edits of a tick to the edge records of a file, in RAM or in the file.

use std::iter;
use std::ops::Range;

use crate::domain::edge_changes::EdgeChanges;
use crate::domain::edit::{self, Edit};
use crate::domain::format::Shape;
use crate::engine::graph_file::{GraphFile, Section};
use crate::engine::sections::IO_SLICE_BYTES;
use crate::platform::error;
use crate::platform::size;

/// Index in the file of `shape` of the edge record that `edit` changes, a synapse the file holds.
fn edit_record(edit: &Edit, shape: Shape) -> u64 {
    (edit.source - shape.first_node) * shape.edges_per_node + u64::from(edit.index)
}

/// Applies `edits`, sorted, to the edge records of a file of `shape` held in RAM, `edges`, and
/// marks them in `changes`. Returns their indices in the file, in order.
pub fn apply_edits_in_ram(
    shape: Shape,
    edges: &mut [u8],
    changes: &mut EdgeChanges,
    edits: &[Edit],
) -> Vec<u64> {
    let size = shape.edge_bytes();
    let mut records: Vec<u64> = Vec::new();
    // Sorted, the edits of one synapse are next to each other.
    for same in edits.chunk_by(|a, b| (a.source, a.index) == (b.source, b.index)) {
        let record = edit_record(&same[0], shape);
        let bytes = &mut edges[size::to_usize(record * size)..size::to_usize((record + 1) * size)];
        for edit in same {
            edit::apply_edit(bytes, edit, shape.dimensions);
        }
        changes.mark(record);
        records.push(record);
    }
    records
}

/// The edits of `edits`, sorted, in runs of adjacent edge records of a file of `shape`, each of
/// at most `most` records: the records and the edits of them. A record no edit names ends a run.
fn edit_runs(
    edits: &[Edit],
    shape: Shape,
    most: u64,
) -> impl Iterator<Item = (Range<u64>, &[Edit])> {
    let mut rest = edits;
    iter::from_fn(move || {
        let first = edit_record(rest.first()?, shape);
        let mut end = first + 1;
        let mut taken = 0;
        // Sorted, the edits name records in order: the last one again, the next one, or later.
        for edit in rest {
            let record = edit_record(edit, shape);
            if record == end && end - first < most {
                end += 1;
            } else if record >= end {
                break;
            }
            taken += 1;
        }
        let (run, after) = rest.split_at(taken);
        rest = after;
        Some((first..end, run))
    })
}

/// Applies `edits`, sorted, to the edge records of `file`: the records they change are read,
/// changed and written back, adjacent ones together, and no other. Returns how many were
/// written. Called at the end of a tick, while the file is "being written".
pub fn apply_edits_in_file(file: &mut GraphFile, edits: &[Edit]) -> error::Result<u64> {
    let shape = file.shape();
    let size = shape.edge_bytes();
    let most = (IO_SLICE_BYTES as u64 / size).max(1);
    let mut bytes: Vec<u8> = Vec::new();
    let mut written = 0u64;
    for (records, run) in edit_runs(edits, shape, most) {
        bytes.resize(size::to_usize((records.end - records.start) * size), 0);
        file.read_at(Section::Edges, records.start * size, &mut bytes)?;
        for edit in run {
            let at = size::to_usize((edit_record(edit, shape) - records.start) * size);
            edit::apply_edit(
                &mut bytes[at..at + size::to_usize(size)],
                edit,
                shape.dimensions,
            );
        }
        file.write_at(Section::Edges, records.start * size, &bytes)?;
        written += records.end - records.start;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;

    use crate::engine::testing;
    use crate::platform::size;

    #[test]
    fn edits_go_in_runs_of_adjacent_records() {
        // Three edges per node: records 3 to 5 are node 1's, 9 and 10 the first two of node 3.
        let shape = testing::shape();
        let edits = [
            testing::edit_of(1, 0, 4, 1),
            testing::edit_of(1, 0, 6, 2),
            testing::edit_of(1, 1, 0, 3),
            testing::edit_of(1, 2, 0, 4),
            testing::edit_of(3, 0, 0, 5),
            testing::edit_of(3, 1, 0, 6),
        ];
        let runs: Vec<(Range<u64>, usize)> = edit_runs(&edits, shape, 100)
            .map(|(records, edits)| (records, edits.len()))
            .collect();
        assert_eq!(runs, [(3..6, 4), (9..11, 2)]);
        // No run is longer than `most` records.
        let runs: Vec<(Range<u64>, usize)> = edit_runs(&edits, shape, 2)
            .map(|(records, edits)| (records, edits.len()))
            .collect();
        assert_eq!(runs, [(3..5, 3), (5..6, 1), (9..11, 2)]);
        assert_eq!(edit_runs(&[], shape, 2).count(), 0);
    }

    #[test]
    fn edits_in_a_file_change_only_the_records_they_name() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let shape = testing::shape();
        let mut file = GraphFile::create_new(
            &path,
            shape,
            crate::domain::synapse_target::heads_bytes(shape.nodes),
        )
        .expect("create");
        let edges = testing::pattern(shape.edge_section_bytes(), 3);
        file.write_at(Section::Edges, 0, &edges).expect("write");
        let edits = [
            testing::edit_of(1, 0, 4, 201),
            testing::edit_of(1, 0, 6, 202),
            testing::edit_of(1, 1, 0, 203),
            testing::edit_of(3, 0, 0, 205),
            testing::edit_of(1000, 2, 0, 206),
        ];
        assert_eq!(apply_edits_in_file(&mut file, &edits).expect("edits"), 4);

        let mut expected = edges.clone();
        let record = size::to_usize(shape.edge_bytes());
        for (edge, value) in [(3, 202), (4, 203), (9, 205), (3002, 206)] {
            // The info bytes are the last five of a record.
            let end = (edge + 1) * record;
            expected[end - 5..end].copy_from_slice(&[value, 0, 0, 0, 0]);
        }
        let bytes = fs::read(&path).expect("read");
        let at = size::to_usize(shape.edge_section_offset());
        let differ: Vec<usize> = (0..edges.len())
            .filter(|&k| bytes[at + k] != expected[k])
            .collect();
        assert!(differ.is_empty(), "bytes that differ: {differ:?}");
    }
}
