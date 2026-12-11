//! GPU tests of the shader helpers in `shaders/navigate.wesl` and of the info helpers a model is
//! written with (`shaders/api.wesl`). Each test runs one entry point of
//! `shaders/navigate_test.wesl` (compiled by build.rs) and compares what it wrote with the host's
//! own computation, from `format.rs`. They need a GPU adapter.

use bytemuck::Zeroable;
use wgpu::{BufferDescriptor, BufferUsages};

use crate::chunk_processor::{NODES_PER_INVOCATION, Params};
use crate::format::{
    self, COORDINATE_BYTES, Dimensions, EDGE_INFO_BYTES, EDGE_VERSION_BYTES, NODE_BYTES,
    NODE_INFO_BYTES, NODE_VERSION_BYTES,
};
use crate::gpu::Gpu;

/// The dimensions the test shader is compiled for: `DIMENSIONS_COUNT` as `constants.wesl`
/// declares it. A run compiles the shader for its file's own number (`Model::wgsl_for`).
const DIMENSIONS: usize = 5;
/// A point of the test shader's space.
type Position = [u32; DIMENSIONS];

/// The test entry points, as WGSL.
const SOURCE: &str = include_str!(concat!(env!("OUT_DIR"), "/navigate_test.wgsl"));
/// `@workgroup_size` of the entry points that run one case per invocation.
const WORKGROUP_SIZE: u32 = 64;
/// What `getLocalNeuronIndex` returns for a position outside the chunk.
const NOT_IN_CHUNK: u32 = u32::MAX;

const NODE: usize = NODE_BYTES as usize;
/// Words a model holds a node's info in, and an edge's: four bytes to a word.
const NODE_INFO_WORDS: usize = (NODE_INFO_BYTES as usize).div_ceil(4);
const EDGE_INFO_WORDS: usize = (EDGE_INFO_BYTES as usize).div_ceil(4);

/// The bindings of one run of a test entry point.
struct Inputs<'data> {
    nodes: &'data [u8],
    edges: &'data [u8],
    params: Params,
    dimensions: Dimensions,
    first_position: Position,
    cases: &'data [u32],
}

impl<'data> Inputs<'data> {
    /// Inputs with one zero word of nodes and edges, no cases, and the first position at the
    /// origin of `dimensions`.
    fn new(dimensions: Dimensions) -> Inputs<'data> {
        Inputs {
            nodes: &[0; 4],
            edges: &[0; 4],
            params: Params {
                node_count: 0,
                edges_per_node: 0,
                dimension_count: dimensions.count() as u32,
                ..Params::zeroed()
            },
            dimensions,
            first_position: [0; DIMENSIONS],
            cases: &[],
        }
    }
}

/// What a run of a test entry point left behind.
struct Outputs {
    results: Vec<u32>,
    nodes: Vec<u8>,
    edges: Vec<u8>,
}

/// Runs `entry` over `workgroups` workgroups with `inputs` bound and a zeroed `results` buffer of
/// `result_words` words, and reads back `results`, `nodes` and `edges`.
fn run(entry: &str, inputs: &Inputs, result_words: usize, workgroups: u32) -> Outputs {
    let gpu = Gpu::try_new(None).expect("GPU adapter");
    let pipeline = gpu.pipeline(SOURCE, entry, &[]).expect("test pipeline");
    let filled = |data: &[u8]| {
        let buffer = gpu.storage(data.len().max(4) as u64).expect("buffer");
        gpu.upload(&buffer, data).expect("upload");
        buffer
    };
    let nodes = filled(inputs.nodes);
    let edges = filled(inputs.edges);
    let dimensions = filled(bytemuck::cast_slice(&inputs.dimensions.sizes()));
    let first_position = filled(bytemuck::cast_slice(&inputs.first_position));
    let cases = filled(bytemuck::cast_slice(inputs.cases));
    let results = gpu.storage(4 * result_words as u64).expect("results");
    let params = gpu
        .buffer(&BufferDescriptor {
            label: Some("params"),
            size: size_of::<Params>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
        .expect("params");
    gpu.queue
        .write_buffer(&params, 0, bytemuck::bytes_of(&inputs.params));

    gpu.dispatch(
        &pipeline,
        &[
            &nodes,
            &edges,
            &params,
            &dimensions,
            &first_position,
            &cases,
            &results,
        ],
        workgroups,
    )
    .expect("dispatch");

    let mut out = Outputs {
        results: vec![0; result_words],
        nodes: vec![0; inputs.nodes.len()],
        edges: vec![0; inputs.edges.len()],
    };
    gpu.read_into(&results, bytemuck::cast_slice_mut(&mut out.results))
        .expect("read results");
    gpu.read_into(&nodes, &mut out.nodes).expect("read nodes");
    gpu.read_into(&edges, &mut out.edges).expect("read edges");
    out
}

/// Workgroups for `cases` invocations of a [`WORKGROUP_SIZE`] entry point.
fn groups(cases: usize) -> u32 {
    (cases as u32).div_ceil(WORKGROUP_SIZE)
}

/// Bytes that differ from one index to the next and from `seed` to `seed`.
fn pattern(len: usize, seed: usize) -> Vec<u8> {
    (0..len).map(|k| ((k * 37 + seed) % 251) as u8).collect()
}

/// `bytes` as the shader holds info: little-endian words, the last filled up with zeros.
fn words_of(bytes: &[u8]) -> Vec<u32> {
    let mut words: Vec<u32> = Vec::new();
    for chunk in bytes.chunks(4) {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        words.push(u32::from_le_bytes(word));
    }
    words
}

/// The first `len` bytes of the little-endian `words`.
fn bytes_of(words: &[u32], len: usize) -> Vec<u8> {
    let bytes: &[u8] = bytemuck::cast_slice(words);
    bytes[..len].to_vec()
}

/// Word `k` of the info `writeRecords` writes for `value`: `infoWord` in the test shader.
fn info_word(value: u32, k: usize) -> u32 {
    value ^ (k as u32).wrapping_mul(0x9E37_79B9)
}

/// The position of node `index` of `space`, as the test shader holds one.
fn position_of(space: Dimensions, index: u64) -> Position {
    let mut position = [0; DIMENSIONS];
    position.copy_from_slice(&space.position(index)[..DIMENSIONS]);
    position
}

fn dimensions(sizes: &[u32]) -> Dimensions {
    Dimensions::try_new(sizes).expect("valid dimensions")
}

#[test]
fn constants_match_the_host_layout() {
    // One space for each number of dimensions: the synapse sizes follow from it.
    let spaces: [&[u32]; 5] = [&[9], &[9, 9], &[9, 9, 9], &[9, 9, 9, 9], &[9, 9, 9, 9, 9]];
    for sizes in spaces {
        let space = dimensions(sizes);
        let out = run("constants", &Inputs::new(space), 12, 1);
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
        ];
        for ((name, &shader), &host) in names.iter().zip(&out.results).zip(&host) {
            assert_eq!(u64::from(shader), host, "{name} in a {space} space");
        }
    }
}

#[test]
fn reads_bytes_u16_and_u32_across_word_boundaries() {
    let nodes = pattern(23, 5);
    let edges = pattern(19, 101);
    // The u32 at byte i also reads bytes i + 1 to i + 3, so stop three bytes before the shorter
    // buffer ends.
    let count = edges.len() - 3;
    let inputs = Inputs {
        nodes: &nodes,
        edges: &edges,
        ..Inputs::new(dimensions(&[1]))
    };
    let out = run("readBytes", &inputs, 6 * count, groups(count));
    let u16_at = |bytes: &[u8], i: usize| u32::from(bytes[i]) | u32::from(bytes[i + 1]) << 8;
    let u32_at = |bytes: &[u8], i: usize| words_of(&bytes[i..i + 4])[0];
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
    let space = dimensions(&[7, 11, 13, 3, 2]);
    let indices: Vec<u64> = vec![0, 1, 6, 7, 76, 77, 1000, 1001, 3003, 6005];
    let cases: Vec<u32> = indices
        .iter()
        .flat_map(|&i| position_of(space, i))
        .collect();
    let inputs = Inputs {
        cases: &cases,
        ..Inputs::new(space)
    };
    let out = run("neuronIndex", &inputs, indices.len(), groups(indices.len()));
    let expected: Vec<u32> = indices.iter().map(|&i| i as u32).collect();
    assert_eq!(out.results, expected);
}

#[test]
fn neuron_index_wraps_modulo_2_pow_32() {
    let space = dimensions(&[65_536, 65_536, 65_536]);
    // Index 1 + 65536 + 2^32 and 65535 + 65535 · 2^16 + 65535 · 2^32 = 2^48 - 1.
    let cases: Vec<u32> = [[1, 1, 1, 0, 0], [65_535, 65_535, 65_535, 0, 0]]
        .concat()
        .to_vec();
    let inputs = Inputs {
        cases: &cases,
        ..Inputs::new(space)
    };
    let out = run("neuronIndex", &inputs, 2, 1);
    assert_eq!(out.results, [65_537, u32::MAX]);
}

#[test]
fn position_after_carries_through_every_dimension() {
    let space = dimensions(&[2, 3, 5, 7, 11]);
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
        cases.extend(position_of(space, start));
        cases.push(count);
    }
    cases.extend(position_of(space, last));
    cases.push(1);
    let count = steps.len() + 1;
    let inputs = Inputs {
        cases: &cases,
        ..Inputs::new(space)
    };
    let out = run(
        "positionAfterSteps",
        &inputs,
        DIMENSIONS * count,
        groups(count),
    );
    for (k, &(start, step)) in steps.iter().enumerate() {
        let got = &out.results[DIMENSIONS * k..DIMENSIONS * (k + 1)];
        let expected = position_of(space, start + u64::from(step));
        assert_eq!(got, expected, "{step} steps after node {start}");
    }
    let wrapped = &out.results[DIMENSIONS * steps.len()..];
    assert_eq!(wrapped, [0; DIMENSIONS], "one step after the last node");
}

#[test]
fn reads_neuron_versions_info_and_positions() {
    let space = dimensions(&[300, 2, 1000]);
    // Odd count, so records start at every byte offset within a word; the chunk starts at node
    // 599, so positions carry into dimensions 1 and 2.
    let count = 9usize;
    let first = 599u64;
    let mut nodes = pattern(count * NODE, 11);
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
        first_position: position_of(space, first),
        ..Inputs::new(space)
    };
    let per_neuron = 1 + NODE_INFO_WORDS + DIMENSIONS;
    let out = run("neuronRecords", &inputs, per_neuron * count, 1);
    for (k, record) in nodes.chunks_exact(NODE).enumerate() {
        let got = &out.results[per_neuron * k..per_neuron * (k + 1)];
        let info = words_of(&record[1..]);
        assert_eq!(got[0], 200 + k as u32, "version of neuron {k}");
        assert_eq!(got[1..1 + info.len()], info[..], "info of neuron {k}");
        let position = position_of(space, first + k as u64);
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
        let space = dimensions(sizes);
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
        let mut edges = pattern(synapses * edge, 23);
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
            first_position: position_of(space, first),
            ..Inputs::new(space)
        };
        let per_synapse = 1 + DIMENSIONS + EDGE_INFO_WORDS + 1 + DIMENSIONS;
        let out = run("synapseRecords", &inputs, per_synapse * synapses, 1);
        for (s, record) in edges.chunks_exact(edge).enumerate() {
            let (n, i) = (s / edges_per_node, s % edges_per_node);
            let label = format!("synapse {i} of neuron {n} in a {space} space");
            let got = &out.results[per_synapse * s..per_synapse * (s + 1)];
            let (version, rest) = got.split_at(1);
            let (to, rest) = rest.split_at(DIMENSIONS);
            let (info, rest) = rest.split_at(EDGE_INFO_WORDS);
            let (neuron, from) = rest.split_at(1);
            // The bytes the record doesn't have read as zeros.
            let expected_info = words_of(&record[1 + to_bytes..]);
            assert_eq!(version, [100 + s as u32], "version of {label}");
            assert_eq!(to, targets[s], "to of {label}");
            assert_eq!(info, expected_info, "info of {label}");
            assert_eq!(neuron, [n as u32], "source neuron of {label}");
            assert_eq!(
                from,
                position_of(space, first + n as u64),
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
        first_position: position_of(space, first),
        cases: &cases,
        ..Inputs::new(space)
    };
    run(
        "localNeuronIndex",
        &inputs,
        positions.len(),
        groups(positions.len()),
    )
    .results
}

#[test]
fn local_neuron_index_finds_only_neurons_of_the_chunk() {
    let space = dimensions(&[7, 11, 13]);
    // A chunk of nodes 300..396.
    let indices = [0u64, 299, 300, 301, 377, 395, 396, 1000];
    let positions: Vec<Position> = indices.iter().map(|&i| position_of(space, i)).collect();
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
    let space = dimensions(&[65_536, 65_536, 2]);
    let positions = [[5, 0, 0, 0, 0], [5, 0, 1, 0, 0], [9, 0, 1, 0, 0]];
    assert_eq!(
        local_indices(space, 0, 10, &positions),
        [5, NOT_IN_CHUNK, NOT_IN_CHUNK]
    );
    // A chunk across the 2^32 boundary: nodes 2^32 - 2 .. 2^32 + 2.
    let first = (1u64 << 32) - 2;
    let positions = [
        position_of(space, first),
        position_of(space, first + 3),
        position_of(space, first + 4),
    ];
    assert_eq!(
        local_indices(space, first, 4, &positions),
        [0, 3, NOT_IN_CHUNK]
    );
}

#[test]
fn writes_bytes_and_versions_in_place() {
    // 4 dimensions: a synapse record is 14 bytes, so it isn't word-aligned either.
    let space = dimensions(&[2, 2, 2, 2]);
    let edge = space.edge_bytes() as usize;
    let nodes = pattern(3 * NODE, 9);
    let edges = pattern(3 * edge, 41);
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
    let out = run("writeRecords", &inputs, 1, 1);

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
    let space = dimensions(&[2, 2, 2, 2]);
    let edge = space.edge_bytes() as usize;
    let info_at = edge - EDGE_INFO_BYTES as usize;
    let nodes = pattern(5 * NODE + 3, 9);
    let edges = pattern(5 * edge + 6, 41);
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
    let out = run("writeRecords", &inputs, 1, 1);

    let mut expected_nodes = nodes.clone();
    let mut expected_edges = edges.clone();
    for case in cases.chunks_exact(3) {
        let (index, value) = (case[1] as usize, case[2]);
        let info = |words: usize, bytes: u64| -> Vec<u8> {
            let made: Vec<u32> = (0..words).map(|k| info_word(value, k)).collect();
            // What the last word holds past the record's bytes is dropped.
            bytes_of(&made, bytes as usize)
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
    let info = pattern(NODE_INFO_BYTES as usize, 77);
    // High bits that a byte must drop, and four different bytes.
    let value = 0x8A6B_4C2Du32;
    let mut cases = words_of(&info);
    cases.push(value);
    let inputs = Inputs {
        cases: &cases,
        ..Inputs::new(dimensions(&[1]))
    };
    let per_case = 2 + 2 * NODE_INFO_WORDS;
    let out = run("neuronHelpers", &inputs, per_case * info.len(), 1);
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
            integer = words_of(&info[at..at + 4])[0];
            expected_i32[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        assert_eq!(read, [u32::from(info[at]), integer], "byte and i32 at {at}");
        assert_eq!(with_byte, words_of(&expected_byte), "a byte set at {at}");
        assert_eq!(with_i32, words_of(&expected_i32), "an i32 set at {at}");
    }
}

#[test]
fn a_model_reads_and_writes_bytes_and_integers_of_a_synapses_info() {
    // Bytes 3 and 4 are an i16 that straddles the two words, and a negative one.
    let info: Vec<u8> = vec![0x34, 0x12, 0xFE, 0x80, 0xFF];
    let value = 0x8A6B_C72Du32;
    let mut cases = words_of(&info);
    cases.push(value);
    let inputs = Inputs {
        cases: &cases,
        ..Inputs::new(dimensions(&[1]))
    };
    let per_case = 2 + 2 * EDGE_INFO_WORDS;
    let out = run("synapseHelpers", &inputs, per_case * info.len(), 1);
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
        assert_eq!(with_byte, words_of(&expected_byte), "a byte set at {at}");
        assert_eq!(with_i16, words_of(&expected_i16), "an i16 set at {at}");
    }
}
