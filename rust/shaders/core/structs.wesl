import package::core::constants::{DIMENSIONS_COUNT, NODE_INFO_WORDS, EDGE_INFO_WORDS};

// Per-chunk scalars; field for field `Params` in `src/engine/chunk_processor`.
struct Params {
    // Nodes in the chunk.
    nodeCount: u32,
    // Edges per node.
    edgesPerNode: u32,
    // Dimensions the space uses, `DIMENSIONS_COUNT`: an edge stores a coordinate for each.
    dimensionCount: u32,
    // Index within the file (the shard) of the chunk's first node.
    firstNode: u32,
    // Nodes in the file: the inboxes hold `CHANNELS` values for each.
    shardNodes: u32,
    // The tick being run, counted from 0 since the network was created (its low 32 bits).
    tick: u32,
    // The network's id, which seeds `random`: low and high half.
    networkLow: u32,
    networkHigh: u32,
    // Signals the outbox has room for; 0 when the file is the whole network and needs none.
    outboxCapacity: u32,
    // Records of `incoming` that `deliver` adds to the inboxes.
    incomingCount: u32,
    // The entries of `changed` that one `gather` dispatch copies: from `changedFirst` on,
    // `changedCount` of them (no more than `packed` holds).
    changedFirst: u32,
    changedCount: u32,
    // Edits the edit outbox has room for: `CHANGES` for each node of the chunk.
    editCapacity: u32,
    // Edges the connect outbox has room for: one for each node of the chunk, 0 for a model
    // without `connect`.
    connectCapacity: u32,
}

// A point of the space: one coordinate per dimension, dimension 0 first.
alias Position = array<u32, DIMENSIONS_COUNT>;

// A node's 16 info bytes as four words: byte `b` is bits `8 * (b % 4)` on of word `b / 4`
// (little-endian, as in the file), so word `k` is the u32 in bytes `4k..4k + 4`.
alias NodeInfo = array<u32, NODE_INFO_WORDS>;

// An edge's 5 info bytes as two words, laid out like `NodeInfo`: word 0 is bytes 0..4, and
// the low 8 bits of word 1 are byte 4. The rest of word 1 isn't kept: it reads as 0.
alias EdgeInfo = array<u32, EDGE_INFO_WORDS>;

// What `node` and `initNode` are told about the node they are called for.
struct NodeContext {
    // Where the node is in the space.
    position: Position,
    // A number of this node's own, the same in every tick and on every machine: pass it to
    // `random`.
    seed: u32,
    // The tick being run, counted from 0; 0 in `initNode`.
    tick: u32,
    // The node's version byte: which kind of node it is. Only a set-up file writes it
    // (see `setup.wesl`), so it is 0 in `initNode` and in a file created without one.
    version: u32,
    // The byte of the first entry of the list of the edges that lead to this node, 0 when
    // none does; always 0 in `initNode`. Walk it with `incomingSource`, `incomingIndex` and
    // `nextIncoming` of `api.wesl`. The list is as it was when the tick began. The byte is one
    // of the view of the chunk's lists the GPU holds, and holds for this tick only: a barrier
    // may compact the lists and move their entries, and another chunk, tier or chunk size has
    // another view. It is a cursor for this tick and this node only: keep it in no info or
    // output, and do no arithmetic on it other than passing it to the helpers.
    firstIncoming: u32,
}

// What `node` returns.
struct NodeResult {
    // The node's info bytes after this tick.
    info: NodeInfo,
    // What the node sends along its edges in this tick; 0 sends nothing.
    output: u32,
}

// What `edge` and `initEdge` are told about the edge they are called for, as it was
// when the tick began.
struct EdgeContext {
    // The node the edge comes from.
    source: Position,
    // The node it leads to; all zero in `initEdge`, which chooses it.
    destination: Position,
    // Which of its node's edges it is, from 0.
    index: u32,
    // A number of this edge's own, like `NodeContext.seed`.
    seed: u32,
    // The tick being run, counted from 0; 0 in `initEdge`.
    tick: u32,
    // The edge's version byte: which kind of edge it is. Only a set-up file writes it, so
    // it is 0 in `initEdge` and in a file created without one.
    version: u32,
    // The version byte of the node the edge comes from.
    nodeVersion: u32,
}

// What an edge sends in a tick: `amount` is added to inbox value `channel` of the node the
// edge led to when the tick began, where the node finds it in the next tick. An amount of
// 0, or a channel the model doesn't have, sends nothing.
struct Signal {
    channel: u32,
    amount: i32,
}

// What `edge` returns: what the edge sends in this tick, and its info bytes and the node
// it leads to from the next tick on. A destination outside the space is brought back into it,
// as in `initEdge`.
struct EdgeResult {
    signal: Signal,
    info: EdgeInfo,
    destination: Position,
}

// What `change` returns: an edit of any edge of the network, the `k`th a node asks for in a
// tick. The host applies the edits of a tick once every node has run it, after what `edge`
// made of the edges, sorted by edge (its source's index in the space, then its index) and
// then by the node that asked (its index, then `k`): each sets only what it marks, and a later
// one wins. They are read from the next tick on. An edit of an edge that doesn't exist (an
// index past the edges per node, or a source outside the space) is dropped and counted.
struct EdgeChange {
    // Whether the node asks for this edit at all; nothing else counts without it.
    wanted: bool,
    // The node the edge belongs to.
    source: Position,
    // Which of its edges, from 0.
    index: u32,
    // Whether to set the edge's info bytes, and what to.
    setInfo: bool,
    info: EdgeInfo,
    // Whether to set the node the edge leads to, and which. A destination outside the space
    // is brought back into it, as in `initEdge`.
    setDestination: bool,
    destination: Position,
}

// What `connect` returns: a new edge from the node, to `destination`, which the node asks
// for in a tick. The host adds it at the end of the destination's list (`NodeContext`) once
// every node has run the tick, after the moves of the tick's edges, and the destination's
// node finds it there from the next tick on: its source is the node that asked and its
// index `NO_INDEX` (`constants.wesl`), since the source has no record for it. Nothing else
// of the network changes: it sends nothing and has no record of its own. A destination outside
// the space is brought back into it, as in `initEdge`.
struct Connection {
    // Whether the node asks for an edge at all; nothing else counts without it.
    wanted: bool,
    destination: Position,
}

// A node as a set-up file sees and returns it: its version byte (0..=255, the low 8 bits are
// kept) and its info bytes.
struct Node {
    version: u32,
    info: NodeInfo,
}

// An edge as a set-up file sees and returns it. Where it leads is the model's to say
// (`initEdge`), and is in the context.
struct Edge {
    version: u32,
    info: EdgeInfo,
}

// What `initEdge` returns: the node the new edge leads to and its info bytes.
struct EdgeInit {
    destination: Position,
    info: EdgeInfo,
}
