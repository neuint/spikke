// A model for tests that the edits of edges (`change`) reach the copy of the edges a tick
// reads, also where the edges stay on the GPU from one tick to the next. Wired and edited like
// `nudge.wesl`: node `n` leads to node `n + 1` (wrapping around the space), one edge each,
// and in tick `t` node `n` sets byte 0 of the info of edge 0 of node `n - 1` to `10 + t`
// (k = 0) and of node `n - 2` to `20 + t` (k = 1); node 3's second change names edge 5 of
// node 1 instead, which doesn't exist.
//
// Unlike `nudge.wesl`, an edge sends byte 0 of its info on channel 0 in every tick, and a
// node adds what it reads to the `i32` of its info bytes 0..4. So the node records say which
// info each edge had when a tick read it: a tick that read an edge from before the last
// edits gives other node bytes.

import package::core::structs::{NodeContext, NodeInfo, NodeResult, Signal, EdgeChange, EdgeContext, EdgeInfo, EdgeInit, EdgeResult};
import package::core::constants::DIMENSIONS_COUNT;
import package::core::api::{getDimensionSize, getNodeI32, getEdgeU8, setNodeI32, setEdgeU8};
import package::core::navigate::{getNodeIndex, positionAfter};

const CHANNELS: u32 = 1u;
const CHANGES: u32 = 2u;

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
    return NodeResult(next, 0u);
}

fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult {
    return EdgeResult(Signal(0u, i32(getEdgeU8(info, 0u))), info, context.destination);
}

fn change(info: NodeInfo, output: u32, context: NodeContext, k: u32) -> EdgeChange {
    var nodes = 1u;
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        nodes *= getDimensionSize(d);
    }
    var edit: EdgeChange;
    edit.wanted = true;
    // `k + 1` nodes back is a round of the space less that, forward.
    edit.source = positionAfter(context.position, nodes - 1u - k);
    edit.index = 0u;
    if (getNodeIndex(context.position) == 3u && k == 1u) {
        edit.index = 5u;
    }
    edit.setInfo = true;
    setEdgeU8(&edit.info, 0u, 10u + 10u * k + context.tick);
    return edit;
}
