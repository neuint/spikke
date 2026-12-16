// What is done to a new neuron and a new synapse right after the model made them: nothing, in
// this file, which is the module of a file created without `--setup`. For one created with
// set-up files, `src/domain/model` puts a module in this one's place that calls theirs in order.
//
// A set-up file is a module with one or both of:
//
//   fn setupNeuron(neuron: Neuron, context: NeuronContext) -> Neuron
//   fn setupSynapse(synapse: Synapse, context: SynapseContext) -> Synapse
//
// Each is given the record as it is so far (its version and its info bytes) and returns it as
// it should be. Like a model's functions they must be pure and use integers.

import package::core::structs::{Neuron, NeuronContext, Synapse, SynapseContext};

fn setupNeuron(neuron: Neuron, context: NeuronContext) -> Neuron {
    return neuron;
}

fn setupSynapse(synapse: Synapse, context: SynapseContext) -> Synapse {
    return synapse;
}
