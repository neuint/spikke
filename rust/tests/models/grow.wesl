// A model for tests of nodes that add edges during a run (`connect`), with a closed form.
// Both edges of a node lead to the next node in dimension 0 (wrapping around), and never
// move; nothing is ever sent.
//
// In tick `t` every node asks for an edge to the node whose coordinate 0 is
// `(its own + t + 1) % size 0`, its other coordinates its own: a bijection of the space, so every
// node gains exactly one source in every tick, at the end of its list.
//
// Node info: word 0 the length of the node's list as the tick began, as in `incoming.wesl`.

import package::core::structs::{Connection, NodeContext, NodeInfo, NodeResult, Signal, EdgeContext, EdgeInfo, EdgeInit, EdgeResult};
import package::core::api::{getCoordinate, getDimensionSize, nextIncoming, setCoordinate};

const CHANNELS: u32 = 1u;

fn initNode(context: NodeContext) -> NodeInfo {
    var info: NodeInfo;
    return info;
}

fn initEdge(context: EdgeContext) -> EdgeInit {
    var info: EdgeInfo;
    var destination = context.source;
    // Past the last node of the dimension it is brought back into the space: to node 0.
    setCoordinate(&destination, 0u, getCoordinate(context.source, 0u) + 1u);
    return EdgeInit(destination, info);
}

fn node(info: NodeInfo, inbox: array<i32, CHANNELS>, context: NodeContext) -> NodeResult {
    var next = info;
    var length = 0u;
    var at = context.firstIncoming;
    while (at != 0u) {
        length += 1u;
        at = nextIncoming(at);
    }
    next[0] = length;
    return NodeResult(next, 0u);
}

fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult {
    return EdgeResult(Signal(0u, 0), info, context.destination);
}

fn connect(info: NodeInfo, output: u32, context: NodeContext) -> Connection {
    var destination = context.position;
    let size = getDimensionSize(0u);
    setCoordinate(&destination, 0u, (getCoordinate(context.position, 0u) + context.tick + 1u) % size);
    return Connection(true, destination);
}
