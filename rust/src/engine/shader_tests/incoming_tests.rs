//! The incoming lists read through the shader's helpers, against the host's.

use crate::domain::format::Shape;
use crate::domain::synapse_target::{self, Entry, NO_INDEX, SynapseTargets};
use crate::engine::chunk_processor::Params;
use crate::engine::shader_tests::harness::{self, DIMENSIONS, Inputs};

/// Entries of a list `incomingLists` writes; the test's lists are shorter.
const INCOMING_LIST_ENTRIES: usize = 4;

/// Words `incomingLists` writes for one record: the list's length, then the source and the index
/// of each of its first [`INCOMING_LIST_ENTRIES`] entries.
const INCOMING_RESULTS: usize = 1 + INCOMING_LIST_ENTRIES * (DIMENSIONS + 1);

#[test]
fn incoming_lists_read_like_the_host() {
    // 24 nodes: 200 bytes of heads, then entries of 22 bytes, so every other entry, and the
    // coordinates, index and link in it, start inside a word.
    let space = harness::dimensions(&[3, 2, 2, 1, 2]);
    let shape = Shape::try_new(space, 3).expect("shape");
    assert_eq!(synapse_target::entry_bytes(space), 22);
    let mut targets = SynapseTargets::new(shape);
    // (record, source, index), interleaved so that the lists cross one another in the heap. The
    // index of an even entry (bytes 200 + 44k) is the u32 at bytes 210 + 44k, which straddles
    // two words: those hold indices with every byte set, so a read that drops a word shows.
    let appended: [(u64, u64, u32); 8] = [
        (0, 23, 0x0102_0304),
        (4, 2, 1),
        (0, 7, 2),
        (0, 11, 2),
        (0, 17, NO_INDEX),
        (9, 4, 1),
        (4, 0, 0x7060_5040),
        (23, 13, 1),
    ];
    for (record, source, index) in appended {
        targets.append(record, &space.position(source), index);
    }
    // A hole in the path of node 0's list, between its first and second entries.
    targets
        .remove(0, &space.position(7), 2)
        .expect("node 0's list holds source 7, synapse 2");
    assert_eq!(targets.entries(0).len(), 3, "node 0 keeps a list of three");

    // The view of the chunk of records 4..24, as the GPU holds it for a tick of that chunk: its
    // heads and links are its own bytes, not the section's. Its 168 bytes of heads are whole
    // words, so every other entry of 22 bytes starts inside a word there too.
    let (first, nodes) = (4usize, 20usize);
    let view = targets.view(first as u64, nodes as u64);
    assert_ne!(view, targets.as_bytes(), "the view isn't the section");
    let inputs = Inputs {
        targets: Some(&view),
        params: Params {
            node_count: nodes as u32,
            first_node: first as u32,
            ..Inputs::new(space).params
        },
        ..Inputs::new(space)
    };
    let out = harness::run(
        "incomingLists",
        &inputs,
        nodes * INCOMING_RESULTS,
        harness::groups(nodes),
    );
    for record in 0..nodes {
        let entries: Vec<Entry> = targets.entries((first + record) as u64);
        assert!(entries.len() <= INCOMING_LIST_ENTRIES, "a short list");
        let mut expected: Vec<u32> = vec![0; INCOMING_RESULTS];
        expected[0] = entries.len() as u32;
        for (k, entry) in entries.iter().enumerate() {
            let start = 1 + k * (DIMENSIONS + 1);
            expected[start..start + DIMENSIONS].copy_from_slice(&entry.source[..DIMENSIONS]);
            expected[start + DIMENSIONS] = entry.index;
        }
        let got = &out.results[record * INCOMING_RESULTS..(record + 1) * INCOMING_RESULTS];
        assert_eq!(
            got, expected,
            "node {record}: the length, then source and index of each entry"
        );
    }
}
