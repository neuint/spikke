// A model for tests of synapses that move, with results that have a closed form. Neuron `n`
// leads to neuron `n + 1` (wrapping around the space), one synapse each. Only neuron 0 (the one
// whose coordinate 0 is 0) fires: its output is 1, and its synapse sends 1 on channel 0. From
// tick 2 on that synapse leads to neuron `n + 2`; every other synapse stays where it leads, and
// no synapse changes its info.
//
// Neuron info: bytes 0..4 the sum of everything it read.

import package::core::structs::{NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};
import package::core::api::{getCoordinate, getNeuronI32, setNeuronI32};
import package::core::navigate::positionAfter;

const CHANNELS: u32 = 1u;

fn initNeuron(context: NeuronContext) -> NeuronInfo {
    var info: NeuronInfo;
    return info;
}

fn initSynapse(context: SynapseContext) -> SynapseInit {
    var info: SynapseInfo;
    return SynapseInit(positionAfter(context.source, 1u), info);
}

fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult {
    var next = info;
    var received = inbox;
    setNeuronI32(&next, 0u, getNeuronI32(info, 0u) + received[0]);
    var output = 0u;
    if (getCoordinate(context.position, 0u) == 0u) {
        output = 1u;
    }
    return NeuronResult(next, output);
}

fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult {
    var destination = context.destination;
    if (getCoordinate(context.source, 0u) == 0u && context.tick >= 2u) {
        destination = positionAfter(context.source, 2u);
    }
    return SynapseResult(Signal(0u, i32(output)), info, destination);
}
