//! GPU step for one chunk of consecutive nodes: upload the chunk's records,
//! run the shader, read the records back, and check the placeholder result.

use std::time::Duration;

use bytemuck::{Pod, Zeroable};
use wgpu::{Buffer, BufferDescriptor, BufferUsages, ComputePipeline};

use crate::format::{DIMENSIONS, EDGE_BYTES, NODE_BYTES, Shape};
use crate::gpu::{self, Gpu, Result};

const WORKGROUP_SIZE: u32 = 256;

/// Nodes one shader invocation handles; `NEURONS_PER_INVOCATION` in `shaders/constants.wesl`.
pub const NODES_PER_INVOCATION: u32 = 4;

/// Shader parameters; field for field the WGSL `Params` struct in `shaders/structs.wesl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Params {
    /// Nodes in the chunk.
    pub node_count: u32,
    /// Edges per node.
    pub edges_per_node: u32,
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
    /// Size of each dimension, uploaded once.
    dimensions: Buffer,
    /// Position of the current chunk's first node.
    first_position: Buffer,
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
        let position_bytes = (DIMENSIONS * size_of::<u32>()) as u64;
        let dimensions = gpu.storage(position_bytes)?;
        gpu.upload(&dimensions, bytemuck::cast_slice(&shape.dimensions.sizes()))?;
        Ok(Self {
            gpu,
            shape,
            chunk_nodes,
            pipeline,
            nodes: gpu.storage(chunk_nodes * NODE_BYTES)?,
            edges: gpu.storage(edge_bytes)?,
            params,
            dimensions,
            first_position: gpu.storage(position_bytes)?,
            gpu_time: Duration::ZERO,
        })
    }

    /// Processes nodes `first_node..first_node + count`. `nodes` and `edges`
    /// hold exactly the chunk's records (`NODE_BYTES * count` and
    /// `EDGE_BYTES * count * edges_per_node` bytes) and are updated in place.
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

        let node_versions = versions(nodes, NODE_BYTES);
        let edge_versions = versions(edges, EDGE_BYTES);
        // `first_node` counts within the file; a shard's file starts further into the space.
        let first_position = self
            .shape
            .dimensions
            .position(self.shape.first_node + first_node);

        self.gpu.upload(&self.nodes, nodes)?;
        self.gpu.upload(&self.edges, edges)?;
        self.gpu
            .upload(&self.first_position, bytemuck::cast_slice(&first_position))?;
        let params = Params {
            node_count: count as u32,
            edges_per_node: self.shape.edges_per_node as u32,
        };
        self.gpu
            .queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        let invocations = (count as u32).div_ceil(NODES_PER_INVOCATION);
        self.gpu_time += self.gpu.dispatch(
            &self.pipeline,
            &[
                &self.nodes,
                &self.edges,
                &self.params,
                &self.dimensions,
                &self.first_position,
            ],
            gpu::group_count(invocations, WORKGROUP_SIZE),
        )?;
        self.gpu.read_into(&self.nodes, nodes)?;
        self.gpu.read_into(&self.edges, edges)?;

        check_versions("node", first_node, NODE_BYTES, nodes, &node_versions)?;
        let first_edge = first_node * self.shape.edges_per_node;
        check_versions("edge", first_edge, EDGE_BYTES, edges, &edge_versions)
    }

    /// Total GPU time of every chunk processed so far (wall-clock time of each dispatch if the
    /// device has no timestamp queries).
    #[must_use]
    pub fn gpu_time(&self) -> Duration {
        self.gpu_time
    }
}

/// The version byte (the first) of each `record_bytes`-byte record in `records`.
fn versions(records: &[u8], record_bytes: u64) -> Vec<u8> {
    records
        .chunks_exact(record_bytes as usize)
        .map(|record| record[0])
        .collect()
}

/// Checks the placeholder's mark: the version of every record went up by one (wrapping) from
/// `before`. `first` is the global index of the first record, for the error message.
fn check_versions(
    kind: &str,
    first: u64,
    record_bytes: u64,
    records: &[u8],
    before: &[u8],
) -> Result<()> {
    let after = versions(records, record_bytes);
    let bad = after
        .iter()
        .zip(before)
        .position(|(&after, &before)| after != before.wrapping_add(1));
    match bad {
        Some(k) => Err(format!(
            "{kind} {}: placeholder check failed (version {} after {})",
            first + k as u64,
            after[k],
            before[k]
        )
        .into()),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::Dimensions;

    const NODE: usize = NODE_BYTES as usize;
    const EDGE: usize = EDGE_BYTES as usize;

    /// 7 × 11 × 13 = 1001 nodes, 3 edges per node.
    fn shape() -> Shape {
        Shape::try_new(Dimensions::try_new(&[7, 11, 13]).unwrap(), 3).expect("shape")
    }

    #[test]
    fn counts_versions_of_nodes_and_edges() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let mut processor = ChunkProcessor::try_new(&gpu, shape(), 96).expect("processor");
        // Nodes 960..1001: 41 nodes, not a multiple of 4.
        let count = 41usize;
        let mut nodes = vec![0u8; count * NODE];
        let mut edges = vec![0u8; count * 3 * EDGE];
        for _ in 0..2 {
            processor
                .process(960, &mut nodes, &mut edges)
                .expect("process");
        }
        for (k, record) in nodes.chunks_exact(NODE).enumerate() {
            assert_eq!(record[0], 2, "version of node {k}");
            assert!(record[1..].iter().all(|&b| b == 0), "info of node {k}");
        }
        for (k, record) in edges.chunks_exact(EDGE).enumerate() {
            assert_eq!(record[0], 2, "version of edge {k}");
            assert!(
                record[1..].iter().all(|&b| b == 0),
                "to and info of edge {k}"
            );
        }
    }

    #[test]
    fn versions_wrap_and_other_bytes_are_kept() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let mut processor = ChunkProcessor::try_new(&gpu, shape(), 96).expect("processor");
        // Nodes 5..42: an odd count at an odd start, so records and the upload are unaligned.
        let count = 37usize;
        let mut nodes: Vec<u8> = (0..count * NODE).map(|k| (k * 31 + 7) as u8).collect();
        let mut edges: Vec<u8> = (0..count * 3 * EDGE).map(|k| (k * 17 + 3) as u8).collect();
        // Versions 250..=255, so some wrap to 0.
        for (k, record) in nodes.chunks_exact_mut(NODE).enumerate() {
            record[0] = 250 + (k % 6) as u8;
        }
        for (k, record) in edges.chunks_exact_mut(EDGE).enumerate() {
            record[0] = 250 + (k % 6) as u8;
        }
        let mut nodes_expected = nodes.clone();
        for record in nodes_expected.chunks_exact_mut(NODE) {
            record[0] = record[0].wrapping_add(1);
        }
        let mut edges_expected = edges.clone();
        for record in edges_expected.chunks_exact_mut(EDGE) {
            record[0] = record[0].wrapping_add(1);
        }

        processor
            .process(5, &mut nodes, &mut edges)
            .expect("process");

        assert!(nodes == nodes_expected, "node records differ");
        assert!(edges == edges_expected, "edge records differ");
    }

    #[test]
    fn rejects_chunks_that_dont_fit() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let mut processor = ChunkProcessor::try_new(&gpu, shape(), 8).expect("processor");
        let mut edges = vec![0u8; 9 * 3 * EDGE];
        let err = processor
            .process(0, &mut [0u8; 9 * NODE], &mut edges)
            .unwrap_err()
            .to_string();
        assert!(err.contains("at most 8 per chunk"), "{err}");
        let mut edges = vec![0u8; 2 * 3 * EDGE];
        assert!(
            processor
                .process(1000, &mut [0u8; 2 * NODE], &mut edges)
                .is_err(),
            "chunk runs past the last node"
        );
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
