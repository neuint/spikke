// What neurons change of the synapses of the network, besides what `synapse` makes of each:
// nothing, in this file, which is the module of a model without `change`. For a model with one,
// `src/domain/model` puts a module in this one's place that declares the model's `CHANGES` and
// calls its `change`.
//
// A model that edits synapses declares both:
//
//   const CHANGES: u32 = 2u;   // edits a neuron may ask for in a tick, 1 to 16
//   fn change(info: NeuronInfo, output: u32, context: NeuronContext, k: u32) -> SynapseChange
//
// `change` runs right after `neuron`, for `k` from 0 to `CHANGES - 1`, with the neuron's new
// info and its output: see `SynapseChange` for what it returns and when that counts. Like a
// model's other functions it must be pure and use integers.

import package::core::structs::{NeuronContext, NeuronInfo, SynapseChange};

const CHANGES: u32 = 0u;

fn change(info: NeuronInfo, output: u32, context: NeuronContext, k: u32) -> SynapseChange {
    var none: SynapseChange;
    return none;
}
