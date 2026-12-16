// A second set-up file for tests, with only `setupNeuron`: the version it was given times ten,
// and that version in info byte 9, so the bytes say which set-up file ran first.

import package::core::structs::{Neuron, NeuronContext};
import package::core::api::setNeuronU8;

fn setupNeuron(neuron: Neuron, context: NeuronContext) -> Neuron {
    var info = neuron.info;
    setNeuronU8(&info, 9u, neuron.version);
    return Neuron(neuron.version * 10u, info);
}
