// A model for tests of the socket: a node's output is the sum of everything it ever received
// on channel 0, kept in its info bytes 0..4, and nothing else happens (edges send nothing).
// So a signal sent to a node shows in its output from the tick that reads it on, in every
// later output too, however many of them a client misses.

import package::core::structs::{NodeContext, NodeInfo, NodeResult, Signal, EdgeContext, EdgeInfo, EdgeInit, EdgeResult};
import package::core::api::{getNodeI32, setNodeI32};

const CHANNELS: u32 = 1u;

fn initNode(context: NodeContext) -> NodeInfo {
    var info: NodeInfo;
    return info;
}

fn initEdge(context: EdgeContext) -> EdgeInit {
    var info: EdgeInfo;
    return EdgeInit(context.source, info);
}

fn node(info: NodeInfo, inbox: array<i32, CHANNELS>, context: NodeContext) -> NodeResult {
    var next = info;
    var received = inbox;
    let sum = getNodeI32(info, 0u) + received[0];
    setNodeI32(&next, 0u, sum);
    return NodeResult(next, u32(sum));
}

fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult {
    return EdgeResult(Signal(0u, 0), info, context.destination);
}
