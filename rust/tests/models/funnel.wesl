// A model for tests of replicas whose shards' lists outgrow their room at different ticks: the
// edges `connect` adds all lead into shard 0 of three of a 7x11x13 space, its nodes 0..333,
// so only that shard's lists grow. The edges of a node lead to the next node in
// dimension 0, as in `grow.wesl`, and never move; nothing is ever sent.
//
// In every tick each node of an even index `n` in the space asks for an edge to the node of
// index `n % 333`; the others ask for none.
//
// Node info: word 0 the length of the node's list as the tick began, as in `incoming.wesl`.

import package::core::structs::{Connection, NodeContext, NodeInfo, NodeResult, Signal, EdgeContext, EdgeInfo, EdgeInit, EdgeResult};
import package::core::api::{getCoordinate, getDimensionSize, nextIncoming, setCoordinate};

const CHANNELS: u32 = 1u;

/// The nodes of shard 0 of three of a 7x11x13 space: 0..333.
const SHARD_ZERO_NODES: u32 = 333u;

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
    let width = getDimensionSize(0u);
    let depth = getDimensionSize(1u);
    let index = getCoordinate(context.position, 0u)
        + width * (getCoordinate(context.position, 1u) + depth * getCoordinate(context.position, 2u));
    let into = index % SHARD_ZERO_NODES;
    var destination = context.position;
    setCoordinate(&destination, 0u, into % width);
    setCoordinate(&destination, 1u, (into / width) % depth);
    setCoordinate(&destination, 2u, into / (width * depth));
    return Connection(index % 2u == 0u, destination);
}
