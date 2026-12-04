//! The compute job: allocates the node and edge buffers sized by the CLI
//! arguments and runs one shader invocation per node.

use bytemuck::{Pod, Zeroable};

use crate::gpu::{self, Gpu, Result};

const SOURCE: &str = include_str!("../shaders/compute.wgsl");
const WORKGROUP_SIZE: u32 = 256;
/// Bytes per node record.
const NODE_BYTES: u64 = 12;
/// Bytes per edge record; each node has `edges_per_node` of them.
const EDGE_BYTES: u64 = 14;

/// The two CLI arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Args {
    /// Number of nodes, and of shader invocations.
    pub nodes: u32,
    /// Edge records per node.
    pub edges_per_node: u32,
}

/// Matches `Params` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    node_count: u32,
    edges_per_node: u32,
}

pub fn run(gpu: &Gpu, args: Args) -> Result<()> {
    let node_bytes = NODE_BYTES * u64::from(args.nodes);
    let edge_bytes = EDGE_BYTES * u64::from(args.nodes) * u64::from(args.edges_per_node);

    let pipeline = gpu.pipeline(
        SOURCE,
        "process",
        &[("WORKGROUP_SIZE", WORKGROUP_SIZE.into())],
    )?;
    let nodes = gpu.storage(node_bytes)?;
    let edges = gpu.storage(edge_bytes)?;
    let params = gpu.uniform(&Params {
        node_count: args.nodes,
        edges_per_node: args.edges_per_node,
    });
    println!(
        "  nodes: {node_bytes} bytes ({NODE_BYTES} x {} nodes)",
        args.nodes
    );
    println!(
        "  edges: {edge_bytes} bytes ({EDGE_BYTES} x {} nodes x {} edges per node)",
        args.nodes, args.edges_per_node
    );

    let elapsed = gpu.dispatch(
        &pipeline,
        &[&nodes, &edges, &params],
        gpu::group_count(args.nodes, WORKGROUP_SIZE),
    )?;

    // Each node record starts with its index (see the shader's placeholder).
    let words: Vec<u32> = gpu.read(&nodes)?;
    for node in 0..args.nodes {
        let got = words[3 * node as usize];
        if got != node {
            return Err(
                format!("invocation for node {node} didn't run (record holds {got})").into(),
            );
        }
    }
    println!("  {} invocations in {elapsed:?}, all ran", args.nodes);
    Ok(())
}
