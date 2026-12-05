//! GPU step for one chunk of consecutive nodes: upload the chunk's records,
//! run the shader, read the records back, and check the placeholder result.

use std::time::Duration;

use bytemuck::{Pod, Zeroable};
use wgpu::{Buffer, BufferDescriptor, BufferUsages, ComputePipeline};

use crate::format::{EDGE_BYTES, NODE_BYTES, Shape};
use crate::gpu::{self, Gpu, Result};

const WORKGROUP_SIZE: u32 = 256;

/// Shader parameters; field for field the WGSL `Params` struct.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    node_count: u32,
    edges_per_node: u32,
    first_node_low: u32,
    _pad: u32,
}

/// Runs the shader over chunks of up to `chunk_nodes` nodes, reusing one
/// pipeline and one set of device buffers.
pub struct ChunkProcessor<'gpu> {
    gpu: &'gpu Gpu,
    shape: Shape,
    chunk_nodes: u64,
    pipeline: ComputePipeline,
    nodes: Buffer,
    edges: Buffer,
    params: Buffer,
    gpu_time: Duration,
}

impl<'gpu> ChunkProcessor<'gpu> {
    /// Builds the pipeline and buffers sized for `chunk_nodes` nodes of
    /// `shape`. Fails if the buffers exceed the device's limits.
    pub fn try_new(gpu: &'gpu Gpu, shape: Shape, chunk_nodes: u64) -> Result<Self> {
        if chunk_nodes == 0 {
            return Err("chunk must hold at least one node".into());
        }
        if u32::try_from(shape.edges_per_node).is_err() {
            return Err(format!("{} edges per node exceed u32", shape.edges_per_node).into());
        }
        let edge_bytes = chunk_nodes
            .checked_mul(shape.edges_per_node)
            .and_then(|n| n.checked_mul(EDGE_BYTES))
            .ok_or("chunk edge bytes overflow u64")?;
        // Built by build.rs from shaders/graph.wesl and its imports. Line numbers in shader
        // diagnostics refer to this generated WGSL, not to the .wesl files.
        let pipeline = gpu.pipeline(
            include_str!(concat!(env!("OUT_DIR"), "/graph.wgsl")),
            "process",
            &[("WORKGROUP_SIZE", f64::from(WORKGROUP_SIZE))],
        )?;
        let params = gpu.buffer(&BufferDescriptor {
            label: Some("params"),
            size: size_of::<Params>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })?;
        Ok(Self {
            gpu,
            shape,
            chunk_nodes,
            pipeline,
            nodes: gpu.storage(chunk_nodes * NODE_BYTES)?,
            edges: gpu.storage(edge_bytes)?,
            params,
            gpu_time: Duration::ZERO,
        })
    }

    /// Processes nodes `first_node..first_node + count`. `nodes` and `edges`
    /// hold exactly the chunk's records (`12 * count` and
    /// `14 * count * edges_per_node` bytes) and are updated in place.
    /// Adds the dispatch's GPU time to [`ChunkProcessor::gpu_time`].
    pub fn process(&mut self, first_node: u64, nodes: &mut [u8], edges: &mut [u8]) -> Result<()> {
        let node_bytes = nodes.len() as u64;
        let count = node_bytes / NODE_BYTES;
        if !node_bytes.is_multiple_of(NODE_BYTES)
            || count == 0
            || count > self.chunk_nodes
            || first_node
                .checked_add(count)
                .is_none_or(|end| end > self.shape.nodes)
            || edges.len() as u64 != count * self.shape.edges_per_node * EDGE_BYTES
        {
            return Err(format!(
                "chunk at node {first_node} has {} node bytes and {} edge bytes, which don't \
                 fit {} nodes of at most {} per chunk",
                nodes.len(),
                edges.len(),
                self.shape.nodes,
                self.chunk_nodes
            )
            .into());
        }

        let counts: Vec<u32> = nodes
            .chunks_exact(NODE_BYTES as usize)
            .map(|record| u32::from_le_bytes(record[4..8].try_into().expect("4-byte slice")))
            .collect();

        self.gpu.upload(&self.nodes, nodes)?;
        self.gpu.upload(&self.edges, edges)?;
        let params = Params {
            node_count: count as u32,
            edges_per_node: self.shape.edges_per_node as u32,
            first_node_low: first_node as u32,
            _pad: 0,
        };
        self.gpu
            .queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        self.gpu_time += self.gpu.dispatch(
            &self.pipeline,
            &[&self.nodes, &self.edges, &self.params],
            gpu::group_count(count as u32, WORKGROUP_SIZE),
        )?;
        self.gpu.read_into(&self.nodes, nodes)?;
        self.gpu.read_into(&self.edges, edges)?;

        for (i, (record, before)) in nodes
            .chunks_exact(NODE_BYTES as usize)
            .zip(counts)
            .enumerate()
        {
            let word0 = u32::from_le_bytes(record[0..4].try_into().expect("4-byte slice"));
            let word1 = u32::from_le_bytes(record[4..8].try_into().expect("4-byte slice"));
            let global = first_node + i as u64;
            if word0 != global as u32 || word1 != before.wrapping_add(1) {
                return Err(format!(
                    "node {global}: placeholder check failed (word0 {word0}, word1 {word1})"
                )
                .into());
            }
        }
        Ok(())
    }

    /// Total GPU time of every chunk processed so far (wall-clock time of each dispatch if the
    /// device has no timestamp queries).
    #[must_use]
    pub fn gpu_time(&self) -> Duration {
        self.gpu_time
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_index_and_counts_runs() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let shape = Shape::try_new(1001, 3).expect("shape");
        let mut processor = ChunkProcessor::try_new(&gpu, shape, 74).expect("processor");
        let count = 39usize; // nodes 962..1001, odd
        let mut nodes = vec![0u8; count * 12];
        let mut edges = vec![0u8; count * 3 * 14];
        for _ in 0..2 {
            processor
                .process(962, &mut nodes, &mut edges)
                .expect("process");
        }
        for (k, record) in nodes.chunks_exact(12).enumerate() {
            assert_eq!(
                u32::from_le_bytes(record[0..4].try_into().unwrap()),
                962 + k as u32
            );
            assert_eq!(u32::from_le_bytes(record[4..8].try_into().unwrap()), 2);
        }
        assert!(edges.iter().all(|&b| b == 0));
    }

    #[test]
    fn keeps_word_2_and_edges_with_non_zero_data() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let shape = Shape::try_new(1001, 3).expect("shape");
        let mut processor = ChunkProcessor::try_new(&gpu, shape, 74).expect("processor");
        let count = 39usize; // nodes 962..1001, odd: the edge upload is padded
        let mut nodes = vec![0u8; count * 12];
        for (k, record) in nodes.chunks_exact_mut(12).enumerate() {
            record[0..4].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
            record[4..8].copy_from_slice(&(1000 + k as u32).to_le_bytes());
            record[8..12].copy_from_slice(&(0xA5A5_0000 | k as u32).to_le_bytes());
        }
        let mut edges: Vec<u8> = (0..count * 3 * 14).map(|k| (k * 31 + 7) as u8).collect();
        let edges_before = edges.clone();

        processor
            .process(962, &mut nodes, &mut edges)
            .expect("process");

        for (k, record) in nodes.chunks_exact(12).enumerate() {
            let word = |i: usize| u32::from_le_bytes(record[i..i + 4].try_into().unwrap());
            assert_eq!(word(0), 962 + k as u32, "index of node {k}");
            assert_eq!(word(4), 1001 + k as u32, "run count of node {k}");
            assert_eq!(word(8), 0xA5A5_0000 | k as u32, "word 2 of node {k}");
        }
        assert!(edges == edges_before, "edges changed");
    }

    #[test]
    fn upload_and_read_pad_odd_lengths() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let buffer = gpu.storage(16).expect("buffer");
        let data: Vec<u8> = (1..=14).collect();
        gpu.upload(&buffer, &data).expect("upload");
        let mut out = vec![0u8; 14];
        gpu.read_into(&buffer, &mut out).expect("read");
        assert_eq!(out, data);
    }
}
