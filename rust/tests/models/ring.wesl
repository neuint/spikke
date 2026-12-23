// A model for tests whose results have a closed form. Node `n` leads to the `edges` nodes
// after it (wrapping around the space), so every node has one incoming edge of each index.
// Every node sends in every tick, and edge `i` sends `i + 1` on channel `i % 2`.
//
// Node info: bytes 0..4 what it last read on channel 0, 4..8 on channel 1, 8..12 the sum of
// everything it read on channel 0, 12..16 the tick it last ran.

import package::core::structs::{NodeContext, NodeInfo, NodeResult, Signal, EdgeContext, EdgeInfo, EdgeInit, EdgeResult};
import package::core::api::{getNodeI32, getEdgeU8, setNodeI32, setEdgeU8};
import package::core::navigate::positionAfter;

const CHANNELS: u32 = 2u;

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
    setNodeI32(&next, 0u, received[0]);
    setNodeI32(&next, 4u, received[1]);
    setNodeI32(&next, 8u, getNodeI32(info, 8u) + received[0]);
    setNodeI32(&next, 12u, i32(context.tick));
    return NodeResult(next, 1u);
}

fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult {
    return EdgeResult(Signal(context.index % 2u, i32(getEdgeU8(info, 0u))), info, context.destination);
}
