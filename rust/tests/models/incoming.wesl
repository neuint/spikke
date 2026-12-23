// A model for tests of the lists of the edges that lead to a node, which a node reads in
// a tick. Edges lead to nodes picked at random anywhere in the space, as in the built-in
// model, and never move; nothing is ever sent.
//
// Node info: word 0 the length of the node's list as the tick began, word 1 the sum of
// coordinate 0 of the sources in it.

import package::core::structs::{NodeContext, NodeInfo, NodeResult, Signal, EdgeContext, EdgeInfo, EdgeInit, EdgeResult};
import package::core::api::{getCoordinate, incomingSource, nextIncoming, randomPosition};

const CHANNELS: u32 = 1u;

fn initNode(context: NodeContext) -> NodeInfo {
    var info: NodeInfo;
    return info;
}

fn initEdge(context: EdgeContext) -> EdgeInit {
    var info: EdgeInfo;
    return EdgeInit(randomPosition(context.seed, 1u), info);
}

fn node(info: NodeInfo, inbox: array<i32, CHANNELS>, context: NodeContext) -> NodeResult {
    var next = info;
    var length = 0u;
    var sum = 0u;
    var at = context.firstIncoming;
    while (at != 0u) {
        length += 1u;
        sum += getCoordinate(incomingSource(at), 0u);
        at = nextIncoming(at);
    }
    next[0] = length;
    next[1] = sum;
    return NodeResult(next, 0u);
}

fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult {
    return EdgeResult(Signal(0u, 0), info, context.destination);
}
