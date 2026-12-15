//! Reading node and edge records, and finding a node of the chunk.

use bytemuck::Zeroable;

use crate::domain::format::{self, Dimensions};
use crate::engine::chunk_processor::Params;
use crate::engine::shader_tests::harness::{
    self, DIMENSIONS, EDGE_INFO_WORDS, Inputs, NODE, NODE_INFO_WORDS, NOT_IN_CHUNK, Position,
};

#[test]
fn reads_neuron_versions_info_and_positions() {
    let space = harness::dimensions(&[300, 2, 1000]);
    // Odd count, so records start at every byte offset within a word; the chunk starts at node
    // 599, so positions carry into dimensions 1 and 2.
    let count = 9usize;
    let first = 599u64;
    let mut nodes = harness::pattern(count * NODE, 11);
    for (k, record) in nodes.chunks_exact_mut(NODE).enumerate() {
        record[0] = 200 + k as u8;
    }
    let inputs = Inputs {
        nodes: &nodes,
        params: Params {
            node_count: count as u32,
            edges_per_node: 1,
            dimension_count: space.count() as u32,
            ..Params::zeroed()
        },
        first_position: harness::position_of(space, first),
        ..Inputs::new(space)
    };
    let per_neuron = 1 + NODE_INFO_WORDS + DIMENSIONS;
    let out = harness::run("neuronRecords", &inputs, per_neuron * count, 1);
    for (k, record) in nodes.chunks_exact(NODE).enumerate() {
        let got = &out.results[per_neuron * k..per_neuron * (k + 1)];
        let info = harness::words_of(&record[1..]);
        assert_eq!(got[0], 200 + k as u32, "version of neuron {k}");
        assert_eq!(got[1..1 + info.len()], info[..], "info of neuron {k}");
        let position = harness::position_of(space, first + k as u64);
        assert_eq!(
            got[1 + info.len()..],
            position[..],
            "position of neuron {k}"
        );
    }
}

#[test]
fn reads_synapse_versions_to_info_and_from() {
    // One space for each number of dimensions, so for each synapse record size (8 to 16 bytes).
    // The chunk's neurons carry from dimension 0 into dimension 1 where there is one.
    let spaces: [&[u32]; 5] = [
        &[65_536],
        &[65_536, 3],
        &[65_536, 3, 5],
        &[65_536, 3, 5, 7],
        &[65_536, 3, 5, 7, 11],
    ];
    for sizes in spaces {
        let space = harness::dimensions(sizes);
        let edge = space.edge_bytes() as usize;
        let to_bytes = space.edge_to_bytes() as usize;
        let node_count = 5usize;
        let edges_per_node = 3usize;
        // A line ends at node 65 535, so there the chunk is its last neurons.
        let first = if sizes.len() == 1 { 65_531u64 } else { 65_534 };
        let synapses = node_count * edges_per_node;
        let targets: Vec<Position> = (0..synapses as u32)
            .map(|s| {
                let mut target = [65_535 - s * 1000, s % 3, s % 5, s % 7, s % 11];
                target[sizes.len()..].fill(0);
                target
            })
            .collect();
        let mut edges = harness::pattern(synapses * edge, 23);
        for (s, (record, target)) in edges.chunks_exact_mut(edge).zip(&targets).enumerate() {
            record[0] = 100 + s as u8;
            format::encode_position(target, &mut record[1..1 + to_bytes]);
        }
        let inputs = Inputs {
            edges: &edges,
            params: Params {
                node_count: node_count as u32,
                edges_per_node: edges_per_node as u32,
                dimension_count: space.count() as u32,
                ..Params::zeroed()
            },
            first_position: harness::position_of(space, first),
            ..Inputs::new(space)
        };
        let per_synapse = 1 + DIMENSIONS + EDGE_INFO_WORDS + 1 + DIMENSIONS;
        let out = harness::run("synapseRecords", &inputs, per_synapse * synapses, 1);
        for (s, record) in edges.chunks_exact(edge).enumerate() {
            let (n, i) = (s / edges_per_node, s % edges_per_node);
            let label = format!("synapse {i} of neuron {n} in a {space} space");
            let got = &out.results[per_synapse * s..per_synapse * (s + 1)];
            let (version, rest) = got.split_at(1);
            let (to, rest) = rest.split_at(DIMENSIONS);
            let (info, rest) = rest.split_at(EDGE_INFO_WORDS);
            let (neuron, from) = rest.split_at(1);
            // The bytes the record doesn't have read as zeros.
            let expected_info = harness::words_of(&record[1 + to_bytes..]);
            assert_eq!(version, [100 + s as u32], "version of {label}");
            assert_eq!(to, targets[s], "to of {label}");
            assert_eq!(info, expected_info, "info of {label}");
            assert_eq!(neuron, [n as u32], "source neuron of {label}");
            assert_eq!(
                from,
                harness::position_of(space, first + n as u64),
                "from of {label}"
            );
        }
    }
}

/// Runs `localNeuronIndex` for `positions` in a chunk of `node_count` nodes
/// starting at node `first`.
fn local_indices(
    space: Dimensions,
    first: u64,
    node_count: u32,
    positions: &[Position],
) -> Vec<u32> {
    let cases: Vec<u32> = positions.concat();
    let inputs = Inputs {
        params: Params {
            node_count,
            edges_per_node: 1,
            dimension_count: space.count() as u32,
            ..Params::zeroed()
        },
        first_position: harness::position_of(space, first),
        cases: &cases,
        ..Inputs::new(space)
    };
    harness::run(
        "localNeuronIndex",
        &inputs,
        positions.len(),
        harness::groups(positions.len()),
    )
    .results
}

#[test]
fn local_neuron_index_finds_only_neurons_of_the_chunk() {
    let space = harness::dimensions(&[7, 11, 13]);
    // A chunk of nodes 300..396.
    let indices = [0u64, 299, 300, 301, 377, 395, 396, 1000];
    let positions: Vec<Position> = indices
        .iter()
        .map(|&i| harness::position_of(space, i))
        .collect();
    let got = local_indices(space, 300, 96, &positions);
    let expected = [
        NOT_IN_CHUNK,
        NOT_IN_CHUNK,
        0,
        1,
        77,
        95,
        NOT_IN_CHUNK,
        NOT_IN_CHUNK,
    ];
    assert_eq!(got, expected, "nodes {indices:?}");

    assert_eq!(
        local_indices(space, 300, 0, &positions[2..3]),
        [NOT_IN_CHUNK],
        "an empty chunk holds nothing"
    );
}

#[test]
fn local_neuron_index_is_exact_when_indices_wrap() {
    // Node 2^32 + 5 is at [5, 0, 1]: its index modulo 2^32 is 5, inside a chunk of nodes 0..10,
    // but the node itself isn't.
    let space = harness::dimensions(&[65_536, 65_536, 2]);
    let positions = [[5, 0, 0, 0, 0], [5, 0, 1, 0, 0], [9, 0, 1, 0, 0]];
    assert_eq!(
        local_indices(space, 0, 10, &positions),
        [5, NOT_IN_CHUNK, NOT_IN_CHUNK]
    );
    // A chunk across the 2^32 boundary: nodes 2^32 - 2 .. 2^32 + 2.
    let first = (1u64 << 32) - 2;
    let positions = [
        harness::position_of(space, first),
        harness::position_of(space, first + 3),
        harness::position_of(space, first + 4),
    ];
    assert_eq!(
        local_indices(space, first, 4, &positions),
        [0, 3, NOT_IN_CHUNK]
    );
}
