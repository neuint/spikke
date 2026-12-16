// A model for tests whose results have a closed form. Neuron `n` leads to the `edges` neurons
// after it (wrapping around the space), so every neuron has one incoming synapse of each index.
// Every neuron sends in every tick, and synapse `i` sends `i + 1` on channel `i % 2`.
//
// Neuron info: bytes 0..4 what it last read on channel 0, 4..8 on channel 1, 8..12 the sum of
// everything it read on channel 0, 12..16 the tick it last ran.

import package::core::structs::{NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};
import package::core::api::{getNeuronI32, getSynapseU8, setNeuronI32, setSynapseU8};
import package::core::navigate::positionAfter;

const CHANNELS: u32 = 2u;

fn initNeuron(context: NeuronContext) -> NeuronInfo {
    var info: NeuronInfo;
    return info;
}

fn initSynapse(context: SynapseContext) -> SynapseInit {
    var info: SynapseInfo;
    setSynapseU8(&info, 0u, context.index + 1u);
    return SynapseInit(positionAfter(context.source, context.index + 1u), info);
}

fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult {
    var next = info;
    var received = inbox;
    setNeuronI32(&next, 0u, received[0]);
    setNeuronI32(&next, 4u, received[1]);
    setNeuronI32(&next, 8u, getNeuronI32(info, 8u) + received[0]);
    setNeuronI32(&next, 12u, i32(context.tick));
    return NeuronResult(next, 1u);
}

fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult {
    return SynapseResult(Signal(context.index % 2u, i32(getSynapseU8(info, 0u))), info, context.destination);
}
