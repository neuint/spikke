// The built-in model, used when no `--model FILE` is given: leaky integrate-and-fire neurons
// wired at random. A model file replaces this module; see `api.wesl` for what it must declare
// and what it can call.
//
// Neuron info: bytes 0..4 the potential (i32), bytes 4..8 the threshold (i32), bytes 8..12 the
// drive (i32), the rest unused.
// Synapse info: bytes 0..2 the weight (i16), the rest unused.

import package::core::structs::{NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};
import package::core::api::{getNeuronI32, getSynapseI16, random, randomPosition, setNeuronI32, setSynapseI16};

// One inbox value per neuron: the sum of the weights that reached it.
const CHANNELS: u32 = 1u;

const THRESHOLD: i32 = 64;

// A potential of its own for every neuron, so that they don't all fire in the same tick, and a
// drive of 0 to 23: what the neuron gains in every tick by itself. With a quarter leaking away
// the potential settles at four times the drive, so about a third of the neurons fire without
// being sent anything and keep the network active.
fn initNeuron(context: NeuronContext) -> NeuronInfo {
    var info: NeuronInfo;
    setNeuronI32(&info, 0u, i32(random(context.seed, 0u) % 64u));
    setNeuronI32(&info, 4u, THRESHOLD);
    setNeuronI32(&info, 8u, i32(random(context.seed, 1u) % 24u));
    return info;
}

// Leads to a neuron picked at random anywhere in the space, with a weight of -8 to 23: mostly
// exciting, sometimes inhibiting.
fn initSynapse(context: SynapseContext) -> SynapseInit {
    var info: SynapseInfo;
    setSynapseI16(&info, 0u, i32(random(context.seed, 0u) % 32u) - 8);
    return SynapseInit(randomPosition(context.seed, 1u), info);
}

// A quarter of the potential leaks away, the drive and what arrived are added, and at the
// threshold the neuron fires: it sends 1 and starts again from 0.
fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult {
    var next = info;
    var received = inbox;
    var potential = getNeuronI32(info, 0u);
    potential = potential - potential / 4 + getNeuronI32(info, 8u) + received[0];
    var output = 0u;
    if (potential >= getNeuronI32(info, 4u)) {
        potential = 0;
        output = 1u;
    }
    setNeuronI32(&next, 0u, potential);
    return NeuronResult(next, output);
}

// A firing neuron sends each synapse's weight to the neuron it leads to. Synapses stay as they
// are.
fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult {
    var amount = 0;
    if (output != 0u) {
        amount = getSynapseI16(info, 0u);
    }
    return SynapseResult(Signal(0u, amount), info, context.destination);
}
