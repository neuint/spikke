// A second set-up file for tests, with only `setupNode`: the version it was given times ten,
// and that version in info byte 9, so the bytes say which set-up file ran first.

import package::core::structs::{Node, NodeContext};
import package::core::api::setNodeU8;

fn setupNode(node: Node, context: NodeContext) -> Node {
    var info = node.info;
    setNodeU8(&info, 9u, node.version);
    return Node(node.version * 10u, info);
}
