// A model for tests of set-up files, with results that have a closed form: what a neuron does
// depends on its version byte and on those of its synapses, which only a set-up file sets.
// Wired like `ring.wesl`: neuron `n` leads to the `edges` neurons after it.
//
// A neuron's output is its version; a synapse sends `output × its own version + the version of
// its neuron`. Neuron info: bytes 0..4 the sum of everything it read, byte 4 the version it was
// given in the last tick, byte 5 the ticks it ran.

import package::core::structs::{NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};
import package::core::api::{getNeuronI32, getNeuronU8, setNeuronI32, setNeuronU8};
import package::core::navigate::positionAfter;

const CHANNELS: u32 = 1u;

fn initNeuron(context: NeuronContext) -> NeuronInfo {
    var info: NeuronInfo;
    return info;
}

fn initSynapse(context: SynapseContext) -> SynapseInit {
    var info: SynapseInfo;
    return SynapseInit(positionAfter(context.source, context.index + 1u), info);
}

fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult {
    var next = info;
    var received = inbox;
    setNeuronI32(&next, 0u, getNeuronI32(info, 0u) + received[0]);
    setNeuronU8(&next, 4u, context.version);
    setNeuronU8(&next, 5u, getNeuronU8(info, 5u) + 1u);
    return NeuronResult(next, context.version);
}

fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult {
    // A neuron whose output is 0 sends nothing.
    var amount = 0;
    if (output != 0u) {
        amount = i32(output * context.version + context.neuronVersion);
    }
    return SynapseResult(Signal(0u, amount), info, context.destination);
}
