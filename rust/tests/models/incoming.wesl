// A model for tests of the lists of the synapses that lead to a neuron, which a neuron reads in
// a tick. Synapses lead to neurons picked at random anywhere in the space, as in the built-in
// model, and never move; nothing is ever sent.
//
// Neuron info: word 0 the length of the neuron's list as the tick began, word 1 the sum of
// coordinate 0 of the sources in it.

import package::core::structs::{NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};
import package::core::api::{getCoordinate, incomingSource, nextIncoming, randomPosition};

const CHANNELS: u32 = 1u;

fn initNeuron(context: NeuronContext) -> NeuronInfo {
    var info: NeuronInfo;
    return info;
}

fn initSynapse(context: SynapseContext) -> SynapseInit {
    var info: SynapseInfo;
    return SynapseInit(randomPosition(context.seed, 1u), info);
}

fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult {
    var next = info;
    var length = 0u;
    var sum = 0u;
    var at = context.firstIncoming;
    while (at != 0u) {
        length += 1u;
        sum += getCoordinate(incomingSource(at), 0u);
        at = nextIncoming(at);
    }
    next[0] = length;
    next[1] = sum;
    return NeuronResult(next, 0u);
}

fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult {
    return SynapseResult(Signal(0u, 0), info, context.destination);
}
