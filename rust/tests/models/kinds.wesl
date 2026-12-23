// A model for tests of set-up files, with results that have a closed form: what a node does
// depends on its version byte and on those of its edges, which only a set-up file sets.
// Wired like `ring.wesl`: node `n` leads to the `edges` nodes after it.
//
// A node's output is its version; an edge sends `output × its own version + the version of
// its node`. Node info: bytes 0..4 the sum of everything it read, byte 4 the version it was
// given in the last tick, byte 5 the ticks it ran.

import package::core::structs::{NodeContext, NodeInfo, NodeResult, Signal, EdgeContext, EdgeInfo, EdgeInit, EdgeResult};
import package::core::api::{getNodeI32, getNodeU8, setNodeI32, setNodeU8};
import package::core::navigate::positionAfter;

const CHANNELS: u32 = 1u;

fn initNode(context: NodeContext) -> NodeInfo {
    var info: NodeInfo;
    return info;
}

fn initEdge(context: EdgeContext) -> EdgeInit {
    var info: EdgeInfo;
    return EdgeInit(positionAfter(context.source, context.index + 1u), info);
}

fn node(info: NodeInfo, inbox: array<i32, CHANNELS>, context: NodeContext) -> NodeResult {
    var next = info;
    var received = inbox;
    setNodeI32(&next, 0u, getNodeI32(info, 0u) + received[0]);
    setNodeU8(&next, 4u, context.version);
    setNodeU8(&next, 5u, getNodeU8(info, 5u) + 1u);
    return NodeResult(next, context.version);
}

fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult {
    // A node whose output is 0 sends nothing.
    var amount = 0;
    if (output != 0u) {
        amount = i32(output * context.version + context.nodeVersion);
    }
    return EdgeResult(Signal(0u, amount), info, context.destination);
}
