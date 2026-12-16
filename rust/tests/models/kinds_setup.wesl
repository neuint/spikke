// A set-up file for tests, for `kinds.wesl`: a neuron's version is 1, 2 or 3 by its first
// coordinate and its info byte 8 is 7; synapse `i` gets version `i + 2`, and its info byte 1
// the version of its neuron as the set-up files left it.

import package::core::structs::{Neuron, NeuronContext, Synapse, SynapseContext};
import package::core::api::{getCoordinate, setNeuronU8, setSynapseU8};

fn setupNeuron(neuron: Neuron, context: NeuronContext) -> Neuron {
    var info = neuron.info;
    setNeuronU8(&info, 8u, 7u);
    return Neuron(getCoordinate(context.position, 0u) % 3u + 1u, info);
}

fn setupSynapse(synapse: Synapse, context: SynapseContext) -> Synapse {
    var info = synapse.info;
    setSynapseU8(&info, 1u, context.neuronVersion);
    return Synapse(context.index + 2u, info);
}
