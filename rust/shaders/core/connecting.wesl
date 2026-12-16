// The synapses neurons add to the network during a run: none, in this file, which is the module
// of a model without `connect`. For a model with one, `src/domain/model` puts a module in this
// one's place that sets `CONNECTS` and calls the model's `connect`.
//
// A model that adds synapses declares:
//
//   fn connect(info: NeuronInfo, output: u32, context: NeuronContext) -> Connection
//
// `connect` runs once a tick for every neuron, right after `neuron` and `change`, with the
// neuron's new info and its output: see `Connection` for what it returns and when that counts.
// Like a model's other functions it must be pure and use integers.

import package::core::structs::{Connection, NeuronContext, NeuronInfo};

const CONNECTS: bool = false;

fn connect(info: NeuronInfo, output: u32, context: NeuronContext) -> Connection {
    var none: Connection;
    return none;
}
