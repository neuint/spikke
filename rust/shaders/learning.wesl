// Whether the model changes its synapses in a tick, and how. This file is the module of a model
// without a `learn` function: nothing is learned, and `tick` leaves the synapses alone. For a
// model that has one, `src/model.rs` puts a module in this one's place that calls it.

import package::structs::{NeuronInfo, SynapseContext, SynapseInfo};

const LEARNS: bool = false;

fn learn(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseInfo {
    return info;
}
