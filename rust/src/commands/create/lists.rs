//! The incoming lists of a new file, built from where the synapses of the whole space lead.

use std::ops::Range;

use crate::domain::format::Shape;
use crate::domain::plan::Plan;
use crate::domain::synapse_target::{SynapseTargets, TargetsBuilder};
use crate::engine::chunk_processor::ChunkProcessor;
use crate::platform::error;
use crate::platform::interrupt::Interrupt;

/// The `synapseTarget` section of a new file of `shape`: every synapse of the whole network that
/// leads to a node of the file, in that node's list, by its source's index in the space and then
/// by its own index. A synapse of another shard may lead into the file, so the GPU computes where
/// the synapses of every node of the space lead, in chunks of `plan.chunk_nodes` nodes. The
/// section is held in RAM, in at most `room` bytes (an error past them). `None` when a Ctrl-C
/// stopped it, between two chunks.
pub(super) fn build_targets(
    processor: &mut ChunkProcessor,
    shape: Shape,
    plan: &Plan,
    room: u64,
    interrupt: &Interrupt,
) -> error::Result<Option<SynapseTargets>> {
    let space: u64 = shape.dimensions.node_count();
    let held: Range<u64> = shape.first_node..shape.first_node + shape.nodes;
    let edges: u64 = shape.edges_per_node;
    let mut builder = TargetsBuilder::try_new(shape, room)?;
    let mut first: u64 = 0;
    while first < space {
        if interrupt.is_set() {
            return Ok(None);
        }
        let count: u64 = plan.chunk_nodes.min(space - first);
        let destinations: Vec<u64> = processor.destinations(first, count)?;
        for (synapse, &to) in (0u64..).zip(&destinations) {
            if !held.contains(&to) {
                continue;
            }
            let source = shape.dimensions.position(first + synapse / edges);
            let index = u32::try_from(synapse % edges).expect("edges per node fit u32");
            builder.append(to - shape.first_node, &source, index)?;
        }
        first += count;
    }
    Ok(Some(builder.finish()))
}
