// A model for tests of edges that move, with results that have a closed form. Node `n`
// leads to node `n + 1` (wrapping around the space), one edge each. Only node 0 (the one
// whose coordinate 0 is 0) fires: its output is 1, and its edge sends 1 on channel 0. From
// tick 2 on that edge leads to node `n + 2`; every other edge stays where it leads, and
// no edge changes its info.
//
// Node info: bytes 0..4 the sum of everything it read.

import package::core::structs::{NodeContext, NodeInfo, NodeResult, Signal, EdgeContext, EdgeInfo, EdgeInit, EdgeResult};
import package::core::api::{getCoordinate, getNodeI32, setNodeI32};
import package::core::navigate::positionAfter;

const CHANNELS: u32 = 1u;

fn initNode(context: NodeContext) -> NodeInfo {
    var info: NodeInfo;
    return info;
}

fn initEdge(context: EdgeContext) -> EdgeInit {
    var info: EdgeInfo;
    return EdgeInit(positionAfter(context.source, 1u), info);
}

fn node(info: NodeInfo, inbox: array<i32, CHANNELS>, context: NodeContext) -> NodeResult {
    var next = info;
    var received = inbox;
    setNodeI32(&next, 0u, getNodeI32(info, 0u) + received[0]);
    var output = 0u;
    if (getCoordinate(context.position, 0u) == 0u) {
        output = 1u;
    }
    return NodeResult(next, output);
}

fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult {
    var destination = context.destination;
    if (getCoordinate(context.source, 0u) == 0u && context.tick >= 2u) {
        destination = positionAfter(context.source, 2u);
    }
    return EdgeResult(Signal(0u, i32(output)), info, destination);
}
