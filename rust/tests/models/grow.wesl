// A model for tests of neurons that add synapses during a run (`connect`), with a closed form.
// Both synapses of a neuron lead to the next neuron in dimension 0 (wrapping around), and never
// move; nothing is ever sent.
//
// In tick `t` every neuron asks for a synapse to the neuron whose coordinate 0 is
// `(its own + t + 1) % size 0`, its other coordinates its own: a bijection of the space, so every
// neuron gains exactly one source in every tick, at the end of its list.
//
// Neuron info: word 0 the length of the neuron's list as the tick began, as in `incoming.wesl`.

import package::core::structs::{Connection, NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};
import package::core::api::{getCoordinate, getDimensionSize, nextIncoming, setCoordinate};

const CHANNELS: u32 = 1u;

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
    var destination = context.position;
    let size = getDimensionSize(0u);
    setCoordinate(&destination, 0u, (getCoordinate(context.position, 0u) + context.tick + 1u) % size);
    return Connection(true, destination);
}
