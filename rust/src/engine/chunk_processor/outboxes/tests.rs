//! Tests of `outboxes`.

use super::*;

use crate::domain::format::{Dimensions, Shape, Shard};
use crate::domain::model::Model;
use crate::domain::synapse_target::SynapseTargets;
use crate::engine::chunk_processor::testing::{self, EDGE, NODE};
use crate::platform::gpu::Gpu;

/// A model whose neurons ask for two edits in every tick: neurons of coordinate 0 at 0 set
/// the info and the destination of their own synapse 0 (`k = 0`), and every neuron moves
/// synapse 1 of a neuron outside the space (`k = 1`). Each destination is one step along
/// dimension 0, written a round of the dimension further on.
const EDITING_MODEL: &str = r#"
import package::core::structs::{NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseChange, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};
import package::core::api::{getCoordinate, getDimensionSize, setCoordinate};

const CHANNELS: u32 = 1u;
const CHANGES: u32 = 2u;

fn initNeuron(context: NeuronContext) -> NeuronInfo {
    var info: NeuronInfo;
    return info;
}

fn initSynapse(context: SynapseContext) -> SynapseInit {
    var info: SynapseInfo;
    return SynapseInit(context.source, info);
}

fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult {
    return NeuronResult(info, 0u);
}

fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult {
    return SynapseResult(Signal(0u, 0), info, context.destination);
}

fn change(info: NeuronInfo, output: u32, context: NeuronContext, k: u32) -> SynapseChange {
    var edit: SynapseChange;
    let x = getCoordinate(context.position, 0u);
    edit.wanted = k == 1u || x == 0u;
    edit.source = context.position;
    if (k == 1u) {
        setCoordinate(&edit.source, 0u, 1000u);
    }
    edit.index = k;
    edit.setInfo = k == 0u;
    edit.info[0] = 0x04030201u;
    edit.info[1] = 0x1105u;
    edit.setDestination = true;
    edit.destination = context.position;
    setCoordinate(&edit.destination, 0u, x + getDimensionSize(0u) + 1u);
    return edit;
}
"#;

#[test]
fn a_tick_leaves_the_edits_its_neurons_ask_for() {
    use crate::domain::edit::OUTSIDE;
    use crate::domain::format::Shard;
    let gpu = Gpu::try_new(None).expect("GPU adapter");
    let model = Model::from_source(EDITING_MODEL, "editing").expect("editing model");
    let dimensions = Dimensions::try_new(&[7, 11, 13]).unwrap();
    // The second half of the network, so a neuron's index in the space isn't its index in
    // the file; in chunks of 96, so the edits of several dispatches add up.
    let shape = Shape::try_new_shard(dimensions, 2, Shard::try_new(1, 2).unwrap(), 1)
        .and_then(|shape| shape.with_model(1, model.hash))
        .expect("shape");
    let count = shape.nodes as usize;
    let empty = SynapseTargets::new(shape);
    let mut processor =
        ChunkProcessor::try_new(&gpu, shape, 96, testing::views(96), &model, 0).expect("processor");
    let mut nodes = vec![0u8; count * NODE];
    let mut edges = vec![0u8; count * 2 * EDGE];
    for start in (0..count).step_by(96) {
        let end = (start + 96).min(count);
        let (nodes, edges) = (
            &mut nodes[start * NODE..end * NODE],
            &mut edges[start * 2 * EDGE..end * 2 * EDGE],
        );
        processor
            .create(start as u64, nodes, edges)
            .expect("create");
        processor
            .tick_chunk(start as u64, nodes, edges, &empty)
            .expect("tick");
    }
    let mut edits = processor.take_edits();
    edits.sort();
    assert!(processor.take_edits().is_empty(), "the list starts again");
    let mut expected: Vec<Edit> = Vec::new();
    for node in shape.first_node..shape.first_node + shape.nodes {
        let mut position = dimensions.position(node);
        let wanted = position[0] == 0;
        position[0] = (position[0] + 1) % 7;
        let destination = dimensions.index_of(&position);
        if wanted {
            expected.push(Edit {
                source: node,
                index: 0,
                requester: node,
                k: 0,
                info: Some([1, 2, 3, 4, 5]),
                destination,
            });
        }
        expected.push(Edit {
            source: OUTSIDE,
            index: 1,
            requester: node,
            k: 1,
            info: None,
            destination,
        });
    }
    expected.sort();
    assert_eq!(edits, expected);
}

/// A model whose neurons of coordinate 0 below 3 ask in every tick for a synapse to the
/// neuron one step along dimension 0, written a round of the dimension further on, and the
/// others for none.
const CONNECTING_MODEL: &str = r#"
import package::core::structs::{Connection, NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};
import package::core::api::{getCoordinate, getDimensionSize, setCoordinate};

const CHANNELS: u32 = 1u;

fn initNeuron(context: NeuronContext) -> NeuronInfo {
    var info: NeuronInfo;
    return info;
}

fn initSynapse(context: SynapseContext) -> SynapseInit {
    var info: SynapseInfo;
    return SynapseInit(context.source, info);
}

fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult {
    return NeuronResult(info, 0u);
}

fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult {
    return SynapseResult(Signal(0u, 0), info, context.destination);
}

fn connect(info: NeuronInfo, output: u32, context: NeuronContext) -> Connection {
    var connection: Connection;
    let x = getCoordinate(context.position, 0u);
    connection.wanted = x < 3u;
    connection.destination = context.position;
    setCoordinate(&connection.destination, 0u, x + getDimensionSize(0u) + 1u);
    return connection;
}
"#;

#[test]
fn a_tick_leaves_the_synapses_its_neurons_ask_to_add() {
    use crate::domain::format::Shard;
    let gpu = Gpu::try_new(None).expect("GPU adapter");
    let model = Model::from_source(CONNECTING_MODEL, "connecting").expect("connecting model");
    assert!(model.connects, "the model declares connect");
    let dimensions = Dimensions::try_new(&[7, 11, 13]).unwrap();
    // The second half of the network, so a neuron's index in the space isn't its index in
    // the file; in chunks of 96, so the synapses of several dispatches add up.
    let shape = Shape::try_new_shard(dimensions, 2, Shard::try_new(1, 2).unwrap(), 1)
        .and_then(|shape| shape.with_model(1, model.hash))
        .expect("shape");
    let count = shape.nodes as usize;
    let empty = SynapseTargets::new(shape);
    let mut processor =
        ChunkProcessor::try_new(&gpu, shape, 96, testing::views(96), &model, 0).expect("processor");
    let mut nodes = vec![0u8; count * NODE];
    let mut edges = vec![0u8; count * 2 * EDGE];
    let mut expected: Vec<Connect> = Vec::new();
    for node in shape.first_node..shape.first_node + shape.nodes {
        let mut position = dimensions.position(node);
        if position[0] < 3 {
            position[0] += 1;
            let to = dimensions.index_of(&position).expect("in the space");
            expected.push(Connect { source: node, to });
        }
    }
    for tick in 0..2 {
        for start in (0..count).step_by(96) {
            let end = (start + 96).min(count);
            let (nodes, edges) = (
                &mut nodes[start * NODE..end * NODE],
                &mut edges[start * 2 * EDGE..end * 2 * EDGE],
            );
            if tick == 0 {
                processor
                    .create(start as u64, nodes, edges)
                    .expect("create");
            }
            processor
                .tick_chunk(start as u64, nodes, edges, &empty)
                .expect("tick");
        }
        let mut connects = processor.take_connects();
        connects.sort();
        assert!(
            processor.take_connects().is_empty(),
            "the list starts again"
        );
        assert_eq!(connects, expected, "tick {tick}");
        processor.end_tick().expect("end of tick");
    }
    // A model without `connect` asks for none.
    let model = Model::load(None).expect("built-in model");
    assert!(!model.connects, "the built-in model doesn't connect");
}

/// A synapse whose own result leads elsewhere gives a change of destination, named by its
/// source and index in the space, in the tick it moved in; one whose record the tick wrote
/// with the destination it had gives none. Half `1/2` of a space of 2 × 4 run by the hop
/// model, in chunks of 2: the synapses of the neurons whose coordinate 0 is 0, 4 and 6, lead
/// two neurons on from tick 2, and 6's is in the second chunk.
#[test]
fn take_destinations_names_the_synapses_that_moved() {
    let gpu = Gpu::try_new(None).expect("GPU adapter");
    let hop = Model::from_source(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/models/hop.wesl"
        )),
        "hop",
    )
    .expect("hop");
    let dimensions = Dimensions::try_new(&[2, 4]).unwrap();
    let shape = Shape::try_new_shard(dimensions, 1, Shard::try_new(1, 2).unwrap(), 1)
        .and_then(|shape| shape.with_model(1, 0))
        .expect("shape");
    assert_eq!(shape.first_node, 4);
    let empty = SynapseTargets::new(shape);
    let mut processor =
        ChunkProcessor::try_new(&gpu, shape, 2, testing::views(2), &hop, 0).expect("processor");
    let edge = shape.edge_bytes() as usize;
    let mut nodes = [0u8; 4 * NODE];
    let mut edges = vec![0u8; 4 * edge];
    for start in [0, 2] {
        processor
            .create(
                start as u64,
                &mut nodes[start * NODE..(start + 2) * NODE],
                &mut edges[start * edge..(start + 2) * edge],
            )
            .expect("create");
    }
    for tick in 0..4 {
        for start in [0, 2] {
            processor
                .tick_chunk(
                    start as u64,
                    &mut nodes[start * NODE..(start + 2) * NODE],
                    &mut edges[start * edge..(start + 2) * edge],
                    &empty,
                )
                .expect("tick");
        }
        let mut moved = processor.take_destinations();
        moved.sort();
        let expected: Vec<OwnMove> = if tick == 2 {
            [(4, 6), (6, 0)]
                .map(|(source, destination)| OwnMove::new(source, 0, 1, destination))
                .to_vec()
        } else {
            Vec::new()
        };
        assert_eq!(moved, expected, "tick {tick}");
        assert!(processor.take_destinations().is_empty(), "taken once");
        drop(processor.take_sent());
        processor.end_tick().expect("end");
    }
}
