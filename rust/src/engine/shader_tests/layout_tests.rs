//! The shader's constants and its space arithmetic against the host's.

use crate::domain::format::{
    COORDINATE_BYTES, EDGE_INFO_BYTES, EDGE_VERSION_BYTES, NODE_BYTES, NODE_INFO_BYTES,
    NODE_VERSION_BYTES,
};
use crate::domain::synapse_target::NO_INDEX;
use crate::engine::chunk_processor::NODES_PER_INVOCATION;
use crate::engine::shader_tests::harness::{
    self, DIMENSIONS, EDGE_INFO_WORDS, Inputs, NODE_INFO_WORDS,
};

#[test]
fn constants_match_the_host_layout() {
    // One space for each number of dimensions: the synapse sizes follow from it.
    let spaces: [&[u32]; 5] = [&[9], &[9, 9], &[9, 9, 9], &[9, 9, 9, 9], &[9, 9, 9, 9, 9]];
    for sizes in spaces {
        let space = harness::dimensions(sizes);
        let out = harness::run("constants", &Inputs::new(space), 13, 1);
        let names = [
            "DIMENSIONS_COUNT",
            "COORDINATE_SIZE",
            "NEURON_VERSION_SIZE",
            "NEURON_INFO_SIZE",
            "NEURON_SIZE",
            "SYNAPSE_VERSION_SIZE",
            "SYNAPSE_INFO_SIZE",
            "NEURONS_PER_INVOCATION",
            "getSynapseToSize()",
            "getSynapseSize()",
            "NEURON_INFO_WORDS",
            "SYNAPSE_INFO_WORDS",
            "NO_INDEX",
        ];
        let host = [
            DIMENSIONS as u64,
            COORDINATE_BYTES,
            NODE_VERSION_BYTES,
            NODE_INFO_BYTES,
            NODE_BYTES,
            EDGE_VERSION_BYTES,
            EDGE_INFO_BYTES,
            u64::from(NODES_PER_INVOCATION),
            space.edge_to_bytes(),
            space.edge_bytes(),
            NODE_INFO_WORDS as u64,
            EDGE_INFO_WORDS as u64,
            u64::from(NO_INDEX),
        ];
        for ((name, &shader), &host) in names.iter().zip(&out.results).zip(&host) {
            assert_eq!(u64::from(shader), host, "{name} in a {space} space");
        }
    }
}

#[test]
fn reads_bytes_u16_and_u32_across_word_boundaries() {
    let nodes = harness::pattern(23, 5);
    let edges = harness::pattern(19, 101);
    // The u32 at byte i also reads bytes i + 1 to i + 3, so stop three bytes before the shorter
    // buffer ends.
    let count = edges.len() - 3;
    let inputs = Inputs {
        nodes: &nodes,
        edges: &edges,
        ..Inputs::new(harness::dimensions(&[1]))
    };
    let out = harness::run("readBytes", &inputs, 6 * count, harness::groups(count));
    let u16_at = |bytes: &[u8], i: usize| u32::from(bytes[i]) | u32::from(bytes[i + 1]) << 8;
    let u32_at = |bytes: &[u8], i: usize| harness::words_of(&bytes[i..i + 4])[0];
    for i in 0..count {
        let got = &out.results[6 * i..6 * i + 6];
        let expected = [
            u32::from(nodes[i]),
            u32::from(edges[i]),
            u16_at(&nodes, i),
            u16_at(&edges, i),
            u32_at(&nodes, i),
            u32_at(&edges, i),
        ];
        assert_eq!(
            got, expected,
            "byte {i}: nodes, edges, nodes u16, edges u16, nodes u32, edges u32"
        );
    }
}

#[test]
fn neuron_index_is_mixed_radix_with_dimension_0_first() {
    let space = harness::dimensions(&[7, 11, 13, 3, 2]);
    let indices: Vec<u64> = vec![0, 1, 6, 7, 76, 77, 1000, 1001, 3003, 6005];
    let cases: Vec<u32> = indices
        .iter()
        .flat_map(|&i| harness::position_of(space, i))
        .collect();
    let inputs = Inputs {
        cases: &cases,
        ..Inputs::new(space)
    };
    let out = harness::run(
        "neuronIndex",
        &inputs,
        indices.len(),
        harness::groups(indices.len()),
    );
    let expected: Vec<u32> = indices.iter().map(|&i| i as u32).collect();
    assert_eq!(out.results, expected);
}

#[test]
fn neuron_index_wraps_modulo_2_pow_32() {
    let space = harness::dimensions(&[65_536, 65_536, 65_536]);
    // Index 1 + 65536 + 2^32 and 65535 + 65535 · 2^16 + 65535 · 2^32 = 2^48 - 1.
    let cases: Vec<u32> = [[1, 1, 1, 0, 0], [65_535, 65_535, 65_535, 0, 0]]
        .concat()
        .to_vec();
    let inputs = Inputs {
        cases: &cases,
        ..Inputs::new(space)
    };
    let out = harness::run("neuronIndex", &inputs, 2, 1);
    assert_eq!(out.results, [65_537, u32::MAX]);
}

#[test]
fn position_after_carries_through_every_dimension() {
    let space = harness::dimensions(&[2, 3, 5, 7, 11]);
    let last = space.node_count() - 1;
    // (start, steps): within dimension 0, carries into each higher dimension, a long jump, the
    // last node, and a wrap from the last node to the first.
    let steps: [(u64, u32); 8] = [
        (0, 0),
        (0, 1),
        (1, 1),
        (5, 1),
        (29, 1),
        (209, 1),
        (3, 2000),
        (0, last as u32),
    ];
    let mut cases: Vec<u32> = Vec::new();
    for &(start, count) in &steps {
        cases.extend(harness::position_of(space, start));
        cases.push(count);
    }
    cases.extend(harness::position_of(space, last));
    cases.push(1);
    let count = steps.len() + 1;
    let inputs = Inputs {
        cases: &cases,
        ..Inputs::new(space)
    };
    let out = harness::run(
        "positionAfterSteps",
        &inputs,
        DIMENSIONS * count,
        harness::groups(count),
    );
    for (k, &(start, step)) in steps.iter().enumerate() {
        let got = &out.results[DIMENSIONS * k..DIMENSIONS * (k + 1)];
        let expected = harness::position_of(space, start + u64::from(step));
        assert_eq!(got, expected, "{step} steps after node {start}");
    }
    let wrapped = &out.results[DIMENSIONS * steps.len()..];
    assert_eq!(wrapped, [0; DIMENSIONS], "one step after the last node");
}
