// The edges nodes add to the network during a run: none, in this file, which is the module
// of a model without `connect`. For a model with one, `src/domain/model` puts a module in this
// one's place that sets `CONNECTS` and calls the model's `connect`.
//
// A model that adds edges declares:
//
//   fn connect(info: NodeInfo, output: u32, context: NodeContext) -> Connection
//
// `connect` runs once a tick for every node, right after `node` and `change`, with the
// node's new info and its output: see `Connection` for what it returns and when that counts.
// Like a model's other functions it must be pure and use integers.

import package::core::structs::{Connection, NodeContext, NodeInfo};

const CONNECTS: bool = false;

fn connect(info: NodeInfo, output: u32, context: NodeContext) -> Connection {
    var none: Connection;
    return none;
}
