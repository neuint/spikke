// A model for tests of incoming lists that compact: every edge moves in every tick, so
// each tick leaves a hole for every entry, and the heap compacts every second tick. Edge `i`
// of node `n` starts out leading to node `n + i + 1` (wrapping around the space), and every
// tick it leads one node further, so each tick takes every edge out of one list and appends
// it to another. Nothing is sent and no edge changes its info. A tick only counts: byte 0 of
// every node's info goes up by one, wrapping at 256, as in `still.wesl`.

import package::core::structs::{NodeContext, NodeInfo, NodeResult, Signal, EdgeContext, EdgeInfo, EdgeInit, EdgeResult};
import package::core::api::{getNodeU8, setNodeU8};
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
    setNodeU8(&next, 0u, getNodeU8(info, 0u) + 1u);
    return NodeResult(next, 0u);
}

fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult {
    return EdgeResult(Signal(0u, 0), info, positionAfter(context.destination, 1u));
}
