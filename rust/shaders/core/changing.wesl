// What nodes change of the edges of the network, besides what `edge` makes of each:
// nothing, in this file, which is the module of a model without `change`. For a model with one,
// `src/domain/model` puts a module in this one's place that declares the model's `CHANGES` and
// calls its `change`.
//
// A model that edits edges declares both:
//
//   const CHANGES: u32 = 2u;   // edits a node may ask for in a tick, 1 to 16
//   fn change(info: NodeInfo, output: u32, context: NodeContext, k: u32) -> EdgeChange
//
// `change` runs right after `node`, for `k` from 0 to `CHANGES - 1`, with the node's new
// info and its output: see `EdgeChange` for what it returns and when that counts. Like a
// model's other functions it must be pure and use integers.

import package::core::structs::{NodeContext, NodeInfo, EdgeChange};

const CHANGES: u32 = 0u;

fn change(info: NodeInfo, output: u32, context: NodeContext, k: u32) -> EdgeChange {
    var none: EdgeChange;
    return none;
}
