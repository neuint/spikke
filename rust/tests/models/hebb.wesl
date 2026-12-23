// A model for tests of edges that change their info, with results that have a closed form.
// Wired like `ring.wesl`: node `n` leads to the `edges` nodes after it. A node fires
// (output 1) in every other tick, `1 - (coordinate 0 + tick) % 2`, and then an edge sends its
// weight on channel 0.
//
// In a tick in which its node fires, an edge's weight goes up by one, and it notes the tick.
// Edge info: byte 0 the weight (it starts at `index + 1`), byte 1 the low byte of the tick it
// last changed in. Node info: bytes 0..4 the sum of everything it read.

import package::core::structs::{NodeContext, NodeInfo, NodeResult, Signal, EdgeContext, EdgeInfo, EdgeInit, EdgeResult};
import package::core::api::{getNodeI32, getEdgeU8, setNodeI32, setEdgeU8};
import package::core::navigate::positionAfter;

const CHANNELS: u32 = 1u;

fn initNode(context: NodeContext) -> NodeInfo {
    var info: NodeInfo;
    return info;
}

fn initEdge(context: EdgeContext) -> EdgeInit {
    var info: EdgeInfo;
    setEdgeU8(&info, 0u, context.index + 1u);
    return EdgeInit(positionAfter(context.source, context.index + 1u), info);
}

fn node(info: NodeInfo, inbox: array<i32, CHANNELS>, context: NodeContext) -> NodeResult {
    var next = info;
    var received = inbox;
    var position = context.position;
    setNodeI32(&next, 0u, getNodeI32(info, 0u) + received[0]);
    return NodeResult(next, 1u - (position[0] + context.tick) % 2u);
}

fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult {
    if (output == 0u) {
        return EdgeResult(Signal(0u, 0), info, context.destination);
    }
    var next = info;
    setEdgeU8(&next, 0u, getEdgeU8(info, 0u) + 1u);
    setEdgeU8(&next, 1u, context.tick);
    return EdgeResult(Signal(0u, i32(getEdgeU8(info, 0u))), next, context.destination);
}
