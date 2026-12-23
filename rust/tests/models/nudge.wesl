// A model for tests of nodes that edit edges (`change`), with results that have a closed
// form. Node `n` leads to node `n + 1` (wrapping around the space), one edge each, and
// nothing else happens: no node sends, and neither `node` nor `edge` changes a record.
//
// In tick `t` node `n` asks for two changes, counting around the space: byte 0 of the info of
// edge 0 of node `n - 1` becomes `10 + t` (k = 0), and that of edge 0 of node `n - 2`
// becomes `20 + t` (k = 1). Node 3's second change names edge 5 of node 1 instead, which
// doesn't exist. Nodes are counted by their index in the space, so it runs in a space of any
// number of dimensions.

import package::core::structs::{NodeContext, NodeInfo, NodeResult, Signal, EdgeChange, EdgeContext, EdgeInfo, EdgeInit, EdgeResult};
import package::core::constants::DIMENSIONS_COUNT;
import package::core::api::{getDimensionSize, setEdgeU8};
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
    return NodeResult(info, 0u);
}

fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult {
    return EdgeResult(Signal(0u, 0), info, context.destination);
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
