// A model for tests of incoming lists that compact: every synapse moves in every tick, so
// each tick leaves a hole for every entry, and the heap compacts every second tick. Synapse `i`
// of neuron `n` starts out leading to neuron `n + i + 1` (wrapping around the space), and every
// tick it leads one neuron further, so each tick takes every synapse out of one list and appends
// it to another. Nothing is sent and no synapse changes its info. A tick only counts: byte 0 of
// every neuron's info goes up by one, wrapping at 256, as in `still.wesl`.

import package::core::structs::{NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};
import package::core::api::{getNeuronU8, setNeuronU8};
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
    setNeuronU8(&next, 0u, getNeuronU8(info, 0u) + 1u);
    return NeuronResult(next, 0u);
}

fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult {
    return SynapseResult(Signal(0u, 0), info, positionAfter(context.destination, 1u));
}
