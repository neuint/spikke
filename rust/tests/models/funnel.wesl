// A model for tests of replicas whose shards' lists outgrow their room at different ticks: the
// synapses `connect` adds all lead into shard 0 of three of a 7x11x13 space, its nodes 0..333,
// so only that shard's lists grow. The synapses of a neuron lead to the next neuron in
// dimension 0, as in `grow.wesl`, and never move; nothing is ever sent.
//
// In every tick each neuron of an even index `n` in the space asks for a synapse to the neuron of
// index `n % 333`; the others ask for none.
//
// Neuron info: word 0 the length of the neuron's list as the tick began, as in `incoming.wesl`.

import package::core::structs::{Connection, NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};
import package::core::api::{getCoordinate, getDimensionSize, nextIncoming, setCoordinate};

const CHANNELS: u32 = 1u;

/// The nodes of shard 0 of three of a 7x11x13 space: 0..333.
const SHARD_ZERO_NODES: u32 = 333u;

fn initNeuron(context: NeuronContext) -> NeuronInfo {
    var info: NeuronInfo;
    return info;
}

fn initSynapse(context: SynapseContext) -> SynapseInit {
    var info: SynapseInfo;
    var destination = context.source;
    // Past the last neuron of the dimension it is brought back into the space: to neuron 0.
    setCoordinate(&destination, 0u, getCoordinate(context.source, 0u) + 1u);
    return SynapseInit(destination, info);
}

fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult {
    var next = info;
    var length = 0u;
    var at = context.firstIncoming;
    while (at != 0u) {
        length += 1u;
        at = nextIncoming(at);
    }
    next[0] = length;
    return NeuronResult(next, 0u);
}

fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult {
    return SynapseResult(Signal(0u, 0), info, context.destination);
}

fn connect(info: NeuronInfo, output: u32, context: NeuronContext) -> Connection {
    let width = getDimensionSize(0u);
    let depth = getDimensionSize(1u);
    let index = getCoordinate(context.position, 0u)
        + width * (getCoordinate(context.position, 1u) + depth * getCoordinate(context.position, 2u));
    let into = index % SHARD_ZERO_NODES;
    var destination = context.position;
    setCoordinate(&destination, 0u, into % width);
    setCoordinate(&destination, 1u, (into / width) % depth);
    setCoordinate(&destination, 2u, into / (width * depth));
    return Connection(index % 2u == 0u, destination);
}
