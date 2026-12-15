//! Runs one entry point of `navigate_test.wesl` over buffers the test gives, and reads back
//! what it wrote.

use bytemuck::Zeroable;
use wgpu::{Buffer, BufferDescriptor, BufferUsages};

use crate::domain::format::{Dimensions, EDGE_INFO_BYTES, NODE_BYTES, NODE_INFO_BYTES};
use crate::engine::chunk_processor::Params;
use crate::platform::gpu::Gpu;

/// The dimensions the test shader is compiled for: `DIMENSIONS_COUNT` as `constants.wesl`
/// declares it. A run compiles the shader for its file's own number (`Model::wgsl_for`).
pub(super) const DIMENSIONS: usize = 5;

/// A point of the test shader's space.
pub(super) type Position = [u32; DIMENSIONS];

/// The test entry points, as WGSL.
const SOURCE: &str = include_str!(concat!(env!("OUT_DIR"), "/navigate_test.wgsl"));

/// `@workgroup_size` of the entry points that run one case per invocation.
const WORKGROUP_SIZE: u32 = 64;

/// What `getLocalNeuronIndex` returns for a position outside the chunk.
pub(super) const NOT_IN_CHUNK: u32 = u32::MAX;

pub(super) const NODE: usize = NODE_BYTES as usize;

/// Words a model holds a node's info in, and an edge's: four bytes to a word.
pub(super) const NODE_INFO_WORDS: usize = (NODE_INFO_BYTES as usize).div_ceil(4);

pub(super) const EDGE_INFO_WORDS: usize = (EDGE_INFO_BYTES as usize).div_ceil(4);

/// The bindings of one run of a test entry point.
pub(super) struct Inputs<'data> {
    pub(super) nodes: &'data [u8],
    pub(super) edges: &'data [u8],
    pub(super) params: Params,
    pub(super) dimensions: Dimensions,
    pub(super) first_position: Position,
    pub(super) cases: &'data [u32],
    /// The `synapseTarget` section, bound at 16 for the entry points that read it.
    pub(super) targets: Option<&'data [u8]>,
}

impl<'data> Inputs<'data> {
    /// Inputs with one zero word of nodes and edges, no cases, no `synapseTarget`, and the
    /// first position at the origin of `dimensions`.
    pub(super) fn new(dimensions: Dimensions) -> Inputs<'data> {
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
            targets: None,
        }
    }
}

/// What a run of a test entry point left behind.
pub(super) struct Outputs {
    pub(super) results: Vec<u32>,
    pub(super) nodes: Vec<u8>,
    pub(super) edges: Vec<u8>,
}

/// Runs `entry` over `workgroups` workgroups with `inputs` bound and a zeroed `results` buffer of
/// `result_words` words, and reads back `results`, `nodes` and `edges`.
pub(super) fn run(entry: &str, inputs: &Inputs, result_words: usize, workgroups: u32) -> Outputs {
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

    let buffers: [&Buffer; 7] = [
        &nodes,
        &edges,
        &params,
        &dimensions,
        &first_position,
        &cases,
        &results,
    ];
    match inputs.targets {
        None => gpu.dispatch(&pipeline, &buffers, workgroups),
        Some(bytes) => {
            let targets = filled(bytes);
            let mut numbered: Vec<(u32, &Buffer)> = (0..).zip(buffers).collect();
            numbered.push((16, &targets));
            gpu.dispatch_bindings(&pipeline, &numbered, workgroups)
        }
    }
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
pub(super) fn groups(cases: usize) -> u32 {
    (cases as u32).div_ceil(WORKGROUP_SIZE)
}

/// Bytes that differ from one index to the next and from `seed` to `seed`.
pub(super) fn pattern(len: usize, seed: usize) -> Vec<u8> {
    (0..len).map(|k| ((k * 37 + seed) % 251) as u8).collect()
}

/// `bytes` as the shader holds info: little-endian words, the last filled up with zeros.
pub(super) fn words_of(bytes: &[u8]) -> Vec<u32> {
    let mut words: Vec<u32> = Vec::new();
    for chunk in bytes.chunks(4) {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        words.push(u32::from_le_bytes(word));
    }
    words
}

/// The first `len` bytes of the little-endian `words`.
pub(super) fn bytes_of(words: &[u32], len: usize) -> Vec<u8> {
    let bytes: &[u8] = bytemuck::cast_slice(words);
    bytes[..len].to_vec()
}

/// Word `k` of the info `writeRecords` writes for `value`: `infoWord` in the test shader.
pub(super) fn info_word(value: u32, k: usize) -> u32 {
    value ^ (k as u32).wrapping_mul(0x9E37_79B9)
}

/// The position of node `index` of `space`, as the test shader holds one.
pub(super) fn position_of(space: Dimensions, index: u64) -> Position {
    let mut position = [0; DIMENSIONS];
    position.copy_from_slice(&space.position(index)[..DIMENSIONS]);
    position
}

pub(super) fn dimensions(sizes: &[u32]) -> Dimensions {
    Dimensions::try_new(sizes).expect("valid dimensions")
}
