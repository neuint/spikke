// A model for tests in which nothing happens: new records are zero, a neuron keeps its info and
// never sends. A tick then only counts: every neuron's version goes up by one.

import package::structs::{NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseContext, SynapseInfo, SynapseInit};

const CHANNELS: u32 = 1u;

fn initNeuron(context: NeuronContext) -> NeuronInfo {
    var info: NeuronInfo;
    return info;
}

fn initSynapse(context: SynapseContext) -> SynapseInit {
    var made: SynapseInit;
    return made;
}

fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult {
    return NeuronResult(info, 0u);
}

fn synapse(info: SynapseInfo, output: u32, context: SynapseContext) -> Signal {
    return Signal(0u, 0);
}
