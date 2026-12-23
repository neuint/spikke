// A set-up file for tests, for `kinds.wesl`: a node's version is 1, 2 or 3 by its first
// coordinate and its info byte 8 is 7; edge `i` gets version `i + 2`, and its info byte 1
// the version of its node as the set-up files left it.

import package::core::structs::{Node, NodeContext, Edge, EdgeContext};
import package::core::api::{getCoordinate, setNodeU8, setEdgeU8};

fn setupNode(node: Node, context: NodeContext) -> Node {
    var info = node.info;
    setNodeU8(&info, 8u, 7u);
    return Node(getCoordinate(context.position, 0u) % 3u + 1u, info);
}

fn setupEdge(edge: Edge, context: EdgeContext) -> Edge {
    var info = edge.info;
    setEdgeU8(&info, 1u, context.nodeVersion);
    return Edge(context.index + 2u, info);
}
