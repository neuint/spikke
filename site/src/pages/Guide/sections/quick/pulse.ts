/**
 * The model of the guide's quick start, as the reader saves it: `rust/tests/models/pulse.wesl`,
 * character for character. The test of `../../tests/` holds the two together, and an end-to-end
 * test of `rust/tests/cli.rs` runs the file as the quick start says, so change them together.
 */
export const PULSE = `// A pulse that travels around a ring: every node leads to the next one, a node that holds a
// charge fires, and its edge passes the charge on. The first node starts with one.
//
// Node info: bytes 0..4 the charge the node starts with (i32), bytes 4..8 how many times it
// has fired (i32), the rest unused.
// Edge info: unused.

import package::core::structs::{NodeContext, NodeInfo, NodeResult, Signal, EdgeContext, EdgeInfo, EdgeInit, EdgeResult};
import package::core::api::{getCoordinate, getNodeI32, setNodeI32};
import package::core::navigate::positionAfter;

// One inbox value per node: the charge it was sent.
const CHANNELS: u32 = 1u;

// The first node of the line starts with a charge of 1, the others with none.
fn initNode(context: NodeContext) -> NodeInfo {
    var info: NodeInfo;
    if (getCoordinate(context.position, 0u) == 0u) {
        setNodeI32(&info, 0u, 1);
    }
    return info;
}

// An edge leads to the node after its own; the last node's leads back to the first.
fn initEdge(context: EdgeContext) -> EdgeInit {
    var info: EdgeInfo;
    return EdgeInit(positionAfter(context.source, 1u), info);
}

// A node that holds a charge, its own or one it was sent, fires: it counts that, and is empty
// again.
fn node(info: NodeInfo, inbox: array<i32, CHANNELS>, context: NodeContext) -> NodeResult {
    var next = info;
    var output = 0u;
    if (getNodeI32(info, 0u) + inbox[0] > 0) {
        output = 1u;
        setNodeI32(&next, 4u, getNodeI32(info, 4u) + 1);
    }
    setNodeI32(&next, 0u, 0);
    return NodeResult(next, output);
}

// The edge of a node that fired sends 1 to the node it leads to.
fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult {
    return EdgeResult(Signal(0u, i32(output)), info, context.destination);
}`;

/** What the recording of the quick start's 12 ticks prints: a row a tick, a column a node. */
export const FIRED = Array.from({ length: 12 }, (_, tick) =>
  Array.from({ length: 8 }, (_, node) => (node === tick % 8 ? 1 : 0)).join(' '),
).join('\n');
