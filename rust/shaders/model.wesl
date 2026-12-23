// The built-in model, used when no `--model FILE` is given: leaky integrate-and-fire nodes
// wired at random. A model file replaces this module; see `api.wesl` for what it must declare
// and what it can call.
//
// Node info: bytes 0..4 the potential (i32), bytes 4..8 the threshold (i32), bytes 8..12 the
// drive (i32), the rest unused.
// Edge info: bytes 0..2 the weight (i16), the rest unused.

import package::core::structs::{NodeContext, NodeInfo, NodeResult, Signal, EdgeContext, EdgeInfo, EdgeInit, EdgeResult};
import package::core::api::{getNodeI32, getEdgeI16, random, randomPosition, setNodeI32, setEdgeI16};

// One inbox value per node: the sum of the weights that reached it.
const CHANNELS: u32 = 1u;

const THRESHOLD: i32 = 64;

// A potential of its own for every node, so that they don't all fire in the same tick, and a
// drive of 0 to 23: what the node gains in every tick by itself. With a quarter leaking away
// the potential settles at four times the drive, so about a third of the nodes fire without
// being sent anything and keep the network active.
fn initNode(context: NodeContext) -> NodeInfo {
    var info: NodeInfo;
    setNodeI32(&info, 0u, i32(random(context.seed, 0u) % 64u));
    setNodeI32(&info, 4u, THRESHOLD);
    setNodeI32(&info, 8u, i32(random(context.seed, 1u) % 24u));
    return info;
}

// Leads to a node picked at random anywhere in the space, with a weight of -8 to 23: mostly
// exciting, sometimes inhibiting.
fn initEdge(context: EdgeContext) -> EdgeInit {
    var info: EdgeInfo;
    setEdgeI16(&info, 0u, i32(random(context.seed, 0u) % 32u) - 8);
    return EdgeInit(randomPosition(context.seed, 1u), info);
}

// A quarter of the potential leaks away, the drive and what arrived are added, and at the
// threshold the node fires: it sends 1 and starts again from 0.
fn node(info: NodeInfo, inbox: array<i32, CHANNELS>, context: NodeContext) -> NodeResult {
    var next = info;
    var received = inbox;
    var potential = getNodeI32(info, 0u);
    potential = potential - potential / 4 + getNodeI32(info, 8u) + received[0];
    var output = 0u;
    if (potential >= getNodeI32(info, 4u)) {
        potential = 0;
        output = 1u;
    }
    setNodeI32(&next, 0u, potential);
    return NodeResult(next, output);
}

// A firing node sends each edge's weight to the node it leads to. Edges stay as they
// are.
fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult {
    var amount = 0;
    if (output != 0u) {
        amount = getEdgeI16(info, 0u);
    }
    return EdgeResult(Signal(0u, amount), info, context.destination);
}
