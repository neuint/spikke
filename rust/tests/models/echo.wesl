// A model for tests of what a run keeps of the outputs: a neuron's output says where it is and
// which tick ran, `1 + coordinate 0 + 1000 · tick`, and nothing else happens (synapses send
// nothing, and the info bytes stay zero).

import package::core::structs::{NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};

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
    var position = context.position;
    return NeuronResult(info, 1u + position[0] + 1000u * context.tick);
}

fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult {
    return SynapseResult(Signal(0u, 0), info, context.destination);
}
