// A model for tests of the socket: a neuron's output is the sum of everything it ever received
// on channel 0, kept in its info bytes 0..4, and nothing else happens (synapses send nothing).
// So a signal sent to a neuron shows in its output from the tick that reads it on, in every
// later output too, however many of them a client misses.

import package::core::structs::{NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};
import package::core::api::{getNeuronI32, setNeuronI32};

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
    var next = info;
    var received = inbox;
    let sum = getNeuronI32(info, 0u) + received[0];
    setNeuronI32(&next, 0u, sum);
    return NeuronResult(next, u32(sum));
}

fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult {
    return SynapseResult(Signal(0u, 0), info, context.destination);
}
