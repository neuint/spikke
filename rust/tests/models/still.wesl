// A model for tests in which next to nothing happens: new records are zero and a neuron never
// sends. A tick only counts: byte 0 of every neuron's info goes up by one, wrapping at 256.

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
    var next = info;
    var bytes = info;
    next[0] = (bytes[0] + 1u) & 0xFFu;
    return NeuronResult(next, 0u);
}

fn synapse(info: SynapseInfo, output: u32, context: SynapseContext) -> Signal {
    return Signal(0u, 0);
}
