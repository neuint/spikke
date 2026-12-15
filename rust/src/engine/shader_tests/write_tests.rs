//! Writing records in place, and what a model reads and writes of an info.

use crate::domain::format::{EDGE_INFO_BYTES, NODE_INFO_BYTES};
use crate::engine::shader_tests::harness::{self, EDGE_INFO_WORDS, Inputs, NODE, NODE_INFO_WORDS};

#[test]
fn writes_bytes_and_versions_in_place() {
    // 4 dimensions: a synapse record is 14 bytes, so it isn't word-aligned either.
    let space = harness::dimensions(&[2, 2, 2, 2]);
    let edge = space.edge_bytes() as usize;
    let nodes = harness::pattern(3 * NODE, 9);
    let edges = harness::pattern(3 * edge, 41);
    // (operation, index, value): 0 sets byte `index` of `nodes`, 1 of `edges`, 2 the version of
    // neuron `index`, 3 of synapse `index`. Values carry high bits that must be dropped; the
    // versions of neurons 1 and 2 (bytes 17 and 34) and of synapse 1 (byte 14) are mid-word.
    let cases: [u32; 24] = [
        0, 0, 0x1FF, 0, 5, 0x12, 1, 7, 0xABC, 1, 41, 0x77, 2, 1, 0x1EE, 2, 2, 0x42, 3, 1, 0x99, 3,
        2, 0x55,
    ];
    let inputs = Inputs {
        nodes: &nodes,
        edges: &edges,
        cases: &cases,
        ..Inputs::new(space)
    };
    let out = harness::run("writeRecords", &inputs, 1, 1);

    let mut expected_nodes = nodes.clone();
    let mut expected_edges = edges.clone();
    for case in cases.chunks_exact(3) {
        let (index, value) = (case[1] as usize, case[2] as u8);
        match case[0] {
            0 => expected_nodes[index] = value,
            1 => expected_edges[index] = value,
            2 => expected_nodes[index * NODE] = value,
            _ => expected_edges[index * edge] = value,
        }
    }
    assert_eq!(out.nodes, expected_nodes);
    assert_eq!(out.edges, expected_edges);
}

#[test]
fn writes_u32_and_info_in_place() {
    // 4 dimensions: a synapse record is 14 bytes, so it isn't word-aligned either.
    let space = harness::dimensions(&[2, 2, 2, 2]);
    let edge = space.edge_bytes() as usize;
    let info_at = edge - EDGE_INFO_BYTES as usize;
    let nodes = harness::pattern(5 * NODE + 3, 9);
    let edges = harness::pattern(5 * edge + 6, 41);
    // (operation, index, value): 4 sets the u32 at byte `index` of `nodes`, 5 of `edges`, 6 the
    // info of neuron `index`, 7 of synapse `index`. The u32s start at every offset within a
    // word, past the records the infos are written to. So do the infos of neurons 0 to 3, at
    // bytes 1, 18, 35 and 52; those of synapses 0 to 3 are at bytes 9, 23, 37 and 51 (a
    // synapse's info never starts at an even byte).
    let mut cases: Vec<u32> = Vec::new();
    for k in 0..4u32 {
        cases.extend([4, 69 + 5 * k, 0xA1B2_C3D4 ^ (k * 0x0101_0101)]);
        cases.extend([5, 57 + 5 * k, 0x1F2E_3D4C ^ (k * 0x1010_1010)]);
        cases.extend([6, k, 0xDEAD_BEEF ^ (k * 0x0123_4567)]);
        cases.extend([7, k, 0xFEED_F00D ^ (k * 0x0765_4321)]);
    }
    let inputs = Inputs {
        nodes: &nodes,
        edges: &edges,
        cases: &cases,
        ..Inputs::new(space)
    };
    let out = harness::run("writeRecords", &inputs, 1, 1);

    let mut expected_nodes = nodes.clone();
    let mut expected_edges = edges.clone();
    for case in cases.chunks_exact(3) {
        let (index, value) = (case[1] as usize, case[2]);
        let info = |words: usize, bytes: u64| -> Vec<u8> {
            let made: Vec<u32> = (0..words).map(|k| harness::info_word(value, k)).collect();
            // What the last word holds past the record's bytes is dropped.
            harness::bytes_of(&made, bytes as usize)
        };
        match case[0] {
            4 => expected_nodes[index..index + 4].copy_from_slice(&value.to_le_bytes()),
            5 => expected_edges[index..index + 4].copy_from_slice(&value.to_le_bytes()),
            6 => expected_nodes[index * NODE + 1..(index + 1) * NODE]
                .copy_from_slice(&info(NODE_INFO_WORDS, NODE_INFO_BYTES)),
            _ => expected_edges[index * edge + info_at..(index + 1) * edge]
                .copy_from_slice(&info(EDGE_INFO_WORDS, EDGE_INFO_BYTES)),
        }
    }
    assert_eq!(out.nodes, expected_nodes, "nodes");
    assert_eq!(out.edges, expected_edges, "edges");
}

#[test]
fn a_model_reads_and_writes_bytes_and_integers_of_a_neurons_info() {
    let info = harness::pattern(NODE_INFO_BYTES as usize, 77);
    // High bits that a byte must drop, and four different bytes.
    let value = 0x8A6B_4C2Du32;
    let mut cases = harness::words_of(&info);
    cases.push(value);
    let inputs = Inputs {
        cases: &cases,
        ..Inputs::new(harness::dimensions(&[1]))
    };
    let per_case = 2 + 2 * NODE_INFO_WORDS;
    let out = harness::run("neuronHelpers", &inputs, per_case * info.len(), 1);
    for at in 0..info.len() {
        let got = &out.results[per_case * at..per_case * (at + 1)];
        let (read, written) = got.split_at(2);
        let (with_byte, with_i32) = written.split_at(NODE_INFO_WORDS);
        let mut expected_byte = info.clone();
        expected_byte[at] = value as u8;
        let mut expected_i32 = info.clone();
        let mut integer = 0;
        // An i32 fits at bytes 0 to 12; from 1 on, unless at 4, 8 or 12, it straddles two words.
        if at + 4 <= info.len() {
            integer = harness::words_of(&info[at..at + 4])[0];
            expected_i32[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        assert_eq!(read, [u32::from(info[at]), integer], "byte and i32 at {at}");
        assert_eq!(
            with_byte,
            harness::words_of(&expected_byte),
            "a byte set at {at}"
        );
        assert_eq!(
            with_i32,
            harness::words_of(&expected_i32),
            "an i32 set at {at}"
        );
    }
}

#[test]
fn a_model_reads_and_writes_bytes_and_integers_of_a_synapses_info() {
    // Bytes 3 and 4 are an i16 that straddles the two words, and a negative one.
    let info: Vec<u8> = vec![0x34, 0x12, 0xFE, 0x80, 0xFF];
    let value = 0x8A6B_C72Du32;
    let mut cases = harness::words_of(&info);
    cases.push(value);
    let inputs = Inputs {
        cases: &cases,
        ..Inputs::new(harness::dimensions(&[1]))
    };
    let per_case = 2 + 2 * EDGE_INFO_WORDS;
    let out = harness::run("synapseHelpers", &inputs, per_case * info.len(), 1);
    for at in 0..info.len() {
        let got = &out.results[per_case * at..per_case * (at + 1)];
        let (read, written) = got.split_at(2);
        let (with_byte, with_i16) = written.split_at(EDGE_INFO_WORDS);
        let mut expected_byte = info.clone();
        expected_byte[at] = value as u8;
        let mut expected_i16 = info.clone();
        let mut integer = 0;
        if at + 2 <= info.len() {
            // Sign-extended, as the model gets it.
            integer = i32::from(i16::from_le_bytes([info[at], info[at + 1]])) as u32;
            expected_i16[at..at + 2].copy_from_slice(&(value as u16).to_le_bytes());
        }
        assert_eq!(read, [u32::from(info[at]), integer], "byte and i16 at {at}");
        assert_eq!(
            with_byte,
            harness::words_of(&expected_byte),
            "a byte set at {at}"
        );
        assert_eq!(
            with_i16,
            harness::words_of(&expected_i16),
            "an i16 set at {at}"
        );
    }
}
