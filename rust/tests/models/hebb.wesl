// A model for tests of synapses that change their info, with results that have a closed form.
// Wired like `ring.wesl`: neuron `n` leads to the `edges` neurons after it. A neuron fires
// (output 1) in every other tick, `1 - (coordinate 0 + tick) % 2`, and then a synapse sends its
// weight on channel 0.
//
// In a tick in which its neuron fires, a synapse's weight goes up by one, and it notes the tick.
// Synapse info: byte 0 the weight (it starts at `index + 1`), byte 1 the low byte of the tick it
// last changed in. Neuron info: bytes 0..4 the sum of everything it read.

import package::core::structs::{NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};
import package::core::api::{getNeuronI32, getSynapseU8, setNeuronI32, setSynapseU8};
import package::core::navigate::positionAfter;

const CHANNELS: u32 = 1u;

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
    var position = context.position;
    setNeuronI32(&next, 0u, getNeuronI32(info, 0u) + received[0]);
    return NeuronResult(next, 1u - (position[0] + context.tick) % 2u);
}

fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult {
    if (output == 0u) {
        return SynapseResult(Signal(0u, 0), info, context.destination);
    }
    var next = info;
    setSynapseU8(&next, 0u, getSynapseU8(info, 0u) + 1u);
    setSynapseU8(&next, 1u, context.tick);
    return SynapseResult(Signal(0u, i32(getSynapseU8(info, 0u))), next, context.destination);
}
