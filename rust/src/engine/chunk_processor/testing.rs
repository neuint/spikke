//! What the tests of this folder share.

use crate::domain::format::{Dimensions, NODE_BYTES, Shape};
use crate::domain::model::Model;
use crate::domain::synapse_target::{self, SynapseTargets};
use crate::engine::chunk_processor::params::TEST_MODEL;
use crate::engine::chunk_processor::processor::ChunkProcessor;
use crate::platform::gpu::Gpu;

pub(super) const NODE: usize = NODE_BYTES as usize;

/// An edge of the 3-dimensional [`shape`]: version, 3 coordinates, 5 info bytes.
pub(super) const EDGE: usize = 12;

pub(super) const NODES: usize = 1001;

/// 7 × 11 × 13 = 1001 nodes, 3 edges per node, two channels as [`TEST_MODEL`] has.
pub(super) fn shape() -> Shape {
    Shape::try_new(Dimensions::try_new(&[7, 11, 13]).unwrap(), 3)
        .and_then(|shape| shape.with_model(2, 0))
        .expect("shape")
}

pub(super) fn model() -> Model {
    Model::from_source(TEST_MODEL, "test model").expect("test model")
}

pub(super) fn i32_at(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

/// The whole network after `ticks` ticks, run in chunks of `chunk` nodes: node records, edge
/// records and inboxes.
pub(super) fn run(gpu: &Gpu, chunk: usize, ticks: u64) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let shape = shape();
    let empty = SynapseTargets::new(shape);
    let mut processor =
        ChunkProcessor::try_new(gpu, shape, chunk as u64, views(chunk as u64), &model(), 0)
            .expect("processor");
    let mut nodes = vec![0xAAu8; NODES * NODE];
    let mut edges = vec![0xAAu8; NODES * 3 * EDGE];
    let starts: Vec<usize> = (0..NODES).step_by(chunk).collect();
    for &start in &starts {
        let end = (start + chunk).min(NODES);
        processor
            .create(
                start as u64,
                &mut nodes[start * NODE..end * NODE],
                &mut edges[start * 3 * EDGE..end * 3 * EDGE],
            )
            .expect("create");
    }
    for _ in 0..ticks {
        for &start in &starts {
            let end = (start + chunk).min(NODES);
            processor
                .tick_chunk(
                    start as u64,
                    &mut nodes[start * NODE..end * NODE],
                    &mut edges[start * 3 * EDGE..end * 3 * EDGE],
                    &empty,
                )
                .expect("tick");
        }
        processor.end_tick().expect("end of tick");
    }
    assert_eq!(processor.tick(), ticks);
    let mut inboxes = vec![0u8; NODES * 2 * 4];
    processor.read_inboxes(&mut inboxes).expect("inboxes");
    (nodes, edges, inboxes)
}

/// Room for the view of a chunk of `chunk_nodes` nodes without lists: its heads.
pub(super) fn views(chunk_nodes: u64) -> u64 {
    synapse_target::heads_bytes(chunk_nodes)
}
