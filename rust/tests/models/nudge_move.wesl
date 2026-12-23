// A model for tests of edits of edges (`change`) that move edges across the parts of a
// network, on top of edges that change their own info in every tick, with results that have a
// closed form in a space of 8 nodes (any number of dimensions). Node `n` leads to node
// `n + 1` (wrapping around the space), one edge each, and every edge sends 1 on channel 0 in
// every tick. A node adds what it reads to the `i32` of its info bytes 0..4.
//
// In tick `t` every edge sets byte 1 of its info to `t + 1` and keeps the rest. Every even
// node `n` asks for two edits:
// - k = 0: edge 0 of node `n + 4` (half the space ahead: the other half of the network) leads
//   to node `n + 6` from the next tick on: an edge of the other part, and two of them (of
//   nodes 2 and 6) lead into the other part then.
// - k = 1: the info of edge 0 of node `n + 1` becomes byte 0 `100 + t`, byte 1 200 and the
//   rest 0. It is applied after what `edge` made of it, so it wins.
// Odd nodes ask for nothing.
//
// So after `T >= 2` ticks: the edge of an even node `m` leads to `m + 2` and its info is
// byte 1 `T`; that of an odd node leads to `m + 1` and its info is `100 + T - 1`, 200. Tick 0
// sends 1 to every node; from tick 1 on an even node gets 2 a tick (from `m - 1` and `m - 2`)
// and an odd one nothing. A node reads the sends of ticks `0..T - 1`: an even one has read
// `1 + 2 (T - 2)`, an odd one 1, and its inbox holds 2 or 0.

import package::core::structs::{NodeContext, NodeInfo, NodeResult, Signal, EdgeChange, EdgeContext, EdgeInfo, EdgeInit, EdgeResult};
import package::core::constants::DIMENSIONS_COUNT;
import package::core::api::{getDimensionSize, getNodeI32, setNodeI32, setEdgeU8};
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
    var next = info;
    setEdgeU8(&next, 1u, context.tick + 1u);
    return EdgeResult(Signal(0u, 1), next, context.destination);
}

fn change(info: NodeInfo, output: u32, context: NodeContext, k: u32) -> EdgeChange {
    var edit: EdgeChange;
    if (getNodeIndex(context.position) % 2u != 0u) {
        return edit;
    }
    var nodes = 1u;
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        nodes *= getDimensionSize(d);
    }
    edit.wanted = true;
    edit.index = 0u;
    if (k == 0u) {
        edit.source = positionAfter(context.position, nodes / 2u);
        edit.setDestination = true;
        edit.destination = positionAfter(context.position, nodes / 2u + 2u);
    } else {
        edit.source = positionAfter(context.position, 1u);
        edit.setInfo = true;
        setEdgeU8(&edit.info, 0u, 100u + context.tick);
        setEdgeU8(&edit.info, 1u, 200u);
    }
    return edit;
}
