// The compute shader the host runs over each chunk of consecutive nodes (see `navigate.wesl`
// for the record layout and the space they live in, `api.wesl` for what a model is).
//
// `create` fills a new network: it asks the model for every node's info and for every
// edge's target and info; `destinations` asks it again for where the edges of any range of
// the space lead, so the host can list them at their targets. `tick` advances the chunk's
// nodes by one tick: each reads what it was sent in the tick before (`inbox`), the model's
// `node` gives its new info and its output, and then the model's `edge`, for every edge
// of every node, says what the edge adds to the inbox of the node it leads to
// (`nextInbox`, which the nodes read in the next tick), and what the edge's info and
// destination are from the next tick on.
// A record's version byte says which kind of node or edge it is. It is the user's: a
// set-up file may give it a value in `create` (see `setup.wesl`), and nothing else writes it.
// `tick` only reads it, and passes it to the model in the context.
//
// An edge sends with the info it had, and to the node it led to, when the tick began; what
// `edge` made of it counts from the next tick.
//
// A node may also ask to edit any edge of the network (the model's `change`, see
// `changing.wesl`). Those edits go to `edits`, never into records other invocations own: the
// host applies them once every chunk has run the tick. It may also ask for a new edge of its
// own (the model's `connect`, see `connecting.wesl`), which goes to `connects`: the host adds it
// to the lists at the end of the tick.
//
// A file can be one shard of a network. What an edge sends to a node of another shard goes
// to `outbox`; the host passes it on, and that shard's `deliver` adds it to its `nextInbox`
// before the tick ends, so it is read in the next tick like any other signal.
//
// `tick` writes only the edge records that changed, and lists them in `changed`; `gather`
// then copies those records to `packed`, a batch at a time, so the host reads back only what
// changed.
//
// `tick` also adds every node's new record to `digest`, and `seal`, run once after every chunk
// of a tick, adds what the file's own edges sent: sums that are the same on every machine
// that ran the tick, whatever its chunks, so replicas of a shard can compare results.

import package::core::constants::{CONNECT_RECORD_SIZE, DIGEST_BLOCK_SIZE, DIGEST_WORDS, DIMENSIONS_COUNT, EDIT_RECORD_SIZE, INCOMING_RECORD_SIZE, NODES_PER_INVOCATION, NODE_INFO_WORDS, OUTBOX_RECORD_SIZE};
import package::core::structs::{Connection, Node, NodeContext, Position, Edge, EdgeChange, EdgeContext};
import package::core::bindings::{changed, connects, destinationWords, digest, dimensions, edits, incoming, inbox, nextInbox, outbox, outputs, packed, params, ran};
import package::core::navigate::{NOT_IN_SHARD, getEdgesU32, getIncomingHead, getNodeInfo, getNodePosition, getNodeVersion, getShardNodeIndex, getEdgeIndex, getEdgeInfo, getEdgeSize, getEdgeTo, getEdgeVersion, setNodeInfo, setNodeVersion, setEdgeInfo, setEdgeTo, setEdgeVersion};
import package::core::api::mix;
import package::model::{CHANNELS, initNode, initEdge, node, edge};
import package::core::setup::{setupNode, setupEdge};
import package::core::changing::{CHANGES, change};
import package::core::connecting::{CONNECTS, connect};

override WORKGROUP_SIZE: u32 = 256u;

// The seed of the node at `position`: its own number in this network, wherever the node's
// chunk or shard starts.
fn nodeSeed(position: Position) -> u32 {
    var coordinates = position;
    var seed = mix(params.networkLow, params.networkHigh);
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        seed = mix(seed, coordinates[d]);
    }
    return seed;
}

// The seed of edge `i` of the node whose seed is `seed`.
fn edgeSeed(seed: u32, i: u32) -> u32 {
    return mix(seed ^ 0xA511E9B3u, i);
}

// Number of digest blocks the file's nodes fill.
fn digestBlocks() -> u32 {
    return (params.shardNodes + DIGEST_BLOCK_SIZE - 1u) / DIGEST_BLOCK_SIZE;
}

// Adds the hash `h` of one node's state to block `block` of `digest`. A sum of hashes: the
// same in any order, and a changed node changes it.
fn addToDigest(block: u32, h: u32) {
    for (var j = 0u; j < DIGEST_WORDS; j++) {
        atomicAdd(&digest[block * DIGEST_WORDS + j], mix(h, j + 1u));
    }
}

// Adds the edit `edit`, the `k`th that node `requester` (its index in the file) asked for, to
// `edits`. The source is stored as given, so the host can tell one outside the space; the
// destination is brought back into the space.
fn addEdit(edit: EdgeChange, requester: u32, k: u32) {
    // The outbox has room for every edit of the chunk, so the guard only holds off a host that
    // sized it wrongly.
    let record = atomicAdd(&edits[0], 1u);
    if (record >= params.editCapacity) {
        return;
    }
    let at = 1u + record * EDIT_RECORD_SIZE;
    var source = edit.source;
    var destination = edit.destination;
    var info = edit.info;
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        atomicStore(&edits[at + d], source[d]);
        atomicStore(&edits[at + DIMENSIONS_COUNT + 4u + d], destination[d] % dimensions[d]);
    }
    let flags = select(0u, 1u, edit.setInfo) | select(0u, 2u, edit.setDestination);
    atomicStore(&edits[at + DIMENSIONS_COUNT], edit.index);
    atomicStore(&edits[at + DIMENSIONS_COUNT + 1u], flags);
    atomicStore(&edits[at + DIMENSIONS_COUNT + 2u], info[0]);
    // A record keeps only the low byte of info word 1.
    atomicStore(&edits[at + DIMENSIONS_COUNT + 3u], info[1] & 0xFFu);
    atomicStore(&edits[at + 2u * DIMENSIONS_COUNT + 4u], requester);
    atomicStore(&edits[at + 2u * DIMENSIONS_COUNT + 5u], k);
}

// Adds the edge `connection` that node `requester` (its index in the file) asked for to
// `connects`, its destination brought back into the space.
fn addConnect(connection: Connection, requester: u32) {
    // The outbox has room for an edge from every node of the chunk, so the guard only holds
    // off a host that sized it wrongly.
    let record = atomicAdd(&connects[0], 1u);
    if (record >= params.connectCapacity) {
        return;
    }
    let at = 1u + record * CONNECT_RECORD_SIZE;
    var destination = connection.destination;
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        atomicStore(&connects[at + d], destination[d] % dimensions[d]);
    }
    atomicStore(&connects[at + DIMENSIONS_COUNT], requester);
}

// The node at `position` as `create` makes it: the model's info, then the set-up files'.
fn madeNode(position: Position, seed: u32) -> Node {
    let context = NodeContext(position, seed, 0u, 0u, 0u);
    return setupNode(Node(0u, initNode(context)), context);
}

// Where edge `i` of the node at `position` leads when `create` makes it: what the model's
// `initEdge` says, brought back into the space. `create` and `destinations` both ask it, so
// the lists of a new file are where its edges lead.
fn edgeDestination(position: Position, seed: u32, i: u32, nodeVersion: u32) -> Position {
    var nowhere: Position;
    let made = initEdge(EdgeContext(position, nowhere, i, edgeSeed(seed, i), 0u, 0u, nodeVersion));
    var destination = made.destination;
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        destination[d] = destination[d] % dimensions[d];
    }
    return destination;
}

// One invocation per `NODES_PER_INVOCATION` consecutive nodes of the chunk, so that each
// invocation owns the whole words its node records cover, and the edges of its nodes.
@compute @workgroup_size(WORKGROUP_SIZE)
fn create(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    // Large dispatches are spread over a 2D grid (see `Gpu::dispatch`).
    let invocation = gid.x + gid.y * groups.x * WORKGROUP_SIZE;
    let invocations = (params.nodeCount + NODES_PER_INVOCATION - 1u) / NODES_PER_INVOCATION;
    if (invocation >= invocations) {
        return;
    }

    let first = invocation * NODES_PER_INVOCATION;
    let end = min(first + NODES_PER_INVOCATION, params.nodeCount);
    var nowhere: Position;
    for (var n = first; n < end; n++) {
        let position = getNodePosition(n);
        let seed = nodeSeed(position);
        let nodeMade = madeNode(position, seed);
        let nodeVersion = nodeMade.version & 0xFFu;
        setNodeVersion(n, nodeVersion);
        setNodeInfo(n, nodeMade.info);
        for (var i = 0u; i < params.edgesPerNode; i++) {
            let s = getEdgeIndex(n, i);
            let made = initEdge(EdgeContext(position, nowhere, i, edgeSeed(seed, i), 0u, 0u, nodeVersion));
            let destination = edgeDestination(position, seed, i, nodeVersion);
            let edgeContext = EdgeContext(position, destination, i, edgeSeed(seed, i), 0u, 0u, nodeVersion);
            let edgeMade = setupEdge(Edge(0u, made.info), edgeContext);
            setEdgeVersion(s, edgeMade.version & 0xFFu);
            setEdgeTo(s, destination);
            setEdgeInfo(s, edgeMade.info);
        }
    }
}

// Where the edges of a range of nodes of the space lead when `create` makes them, for the
// host to build the lists of a new file: those of every shard, since an edge may lead into
// another. One invocation per node, `params.nodeCount` of them from `firstPosition` on; it
// writes the `DIMENSIONS_COUNT` coordinates of each of its edges' destinations, edge `i`
// of node `n` from word `(n · edgesPerNode + i) · DIMENSIONS_COUNT` on. Nothing else is read
// or written: a node's version, which `initEdge` is told, is made again here.
@compute @workgroup_size(WORKGROUP_SIZE)
fn destinations(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    let n = gid.x + gid.y * groups.x * WORKGROUP_SIZE;
    if (n >= params.nodeCount) {
        return;
    }
    let position = getNodePosition(n);
    let seed = nodeSeed(position);
    let nodeVersion = madeNode(position, seed).version & 0xFFu;
    for (var i = 0u; i < params.edgesPerNode; i++) {
        var destination = edgeDestination(position, seed, i, nodeVersion);
        let at = (n * params.edgesPerNode + i) * DIMENSIONS_COUNT;
        for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
            destinationWords[at + d] = destination[d];
        }
    }
}

// One invocation per `NODES_PER_INVOCATION` consecutive nodes, as in `create`. Each
// invocation writes the edges of its own nodes that changed, which are whole words (see
// `NODES_PER_INVOCATION`). What edges send is added atomically, and integer addition gives
// the same sum in any order.
@compute @workgroup_size(WORKGROUP_SIZE)
fn tick(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    let invocation = gid.x + gid.y * groups.x * WORKGROUP_SIZE;
    let invocations = (params.nodeCount + NODES_PER_INVOCATION - 1u) / NODES_PER_INVOCATION;
    if (invocation >= invocations) {
        return;
    }

    let first = invocation * NODES_PER_INVOCATION;
    let end = min(first + NODES_PER_INVOCATION, params.nodeCount);
    atomicAdd(&ran[0], end - first);
    for (var n = first; n < end; n++) {
        let position = getNodePosition(n);
        let seed = nodeSeed(position);
        var received: array<i32, CHANNELS>;
        let at = (params.firstNode + n) * CHANNELS;
        for (var c = 0u; c < CHANNELS; c++) {
            received[c] = inbox[at + c];
        }
        let version = getNodeVersion(n);
        // The list of the node's record in the file, from the chunk's view of the lists
        // (binding 16 holds the view, not the whole section).
        let nodeContext = NodeContext(position, seed, params.tick, version, getIncomingHead(params.firstNode + n));
        let result = node(getNodeInfo(n), received, nodeContext);
        setNodeInfo(n, result.info);
        // The node's index in the file, its version and its info bytes, four to a word.
        var written = result.info;
        var h = mix(mix(0x6E6F6465u, params.firstNode + n), version);
        for (var k = 0u; k < NODE_INFO_WORDS; k++) {
            h = mix(h, written[k]);
        }
        addToDigest((params.firstNode + n) / DIGEST_BLOCK_SIZE, h);
        // A whole word per node, so invocations don't share one.
        outputs[n] = result.output;
        // The edits the node asks for, whatever its output; the host applies them after the
        // tick.
        for (var k = 0u; k < CHANGES; k++) {
            let edit = change(result.info, result.output, nodeContext, k);
            if (edit.wanted) {
                addEdit(edit, params.firstNode + n, k);
            }
        }
        // The edge the node asks to add, whatever its output; the host adds it to the lists
        // after the tick.
        if (CONNECTS) {
            let connection = connect(result.info, result.output, nodeContext);
            if (connection.wanted) {
                addConnect(connection, params.firstNode + n);
            }
        }
        // Every edge, in every tick, whatever the output: what it sends, and what it is from
        // the next tick on. The hash of where each edge leads, then its version and its info
        // bytes, after the tick.
        var e = mix(0x65646765u, params.firstNode + n);
        for (var i = 0u; i < params.edgesPerNode; i++) {
            let s = getEdgeIndex(n, i);
            let destination = getEdgeTo(s);
            let edgeVersion = getEdgeVersion(s);
            let context = EdgeContext(position, destination, i, edgeSeed(seed, i), params.tick, edgeVersion, version);
            var edgeInfo = getEdgeInfo(s);
            let made = edge(edgeInfo, result.info, result.output, context);
            // A record keeps only the low byte of info word 1, and a destination in the space.
            var info = made.info;
            info[1] &= 0xFFu;
            var leadsTo = made.destination;
            var ledTo = destination;
            var differs = info[0] != edgeInfo[0] || info[1] != edgeInfo[1];
            for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
                leadsTo[d] = leadsTo[d] % dimensions[d];
                differs = differs || leadsTo[d] != ledTo[d];
                e = mix(e, leadsTo[d]);
            }
            if (differs) {
                setEdgeTo(s, leadsTo);
                setEdgeInfo(s, info);
                // The list has room for every edge of the chunk; the guard only holds off a
                // host that sized it wrongly.
                let entry = atomicAdd(&changed[0], 1u);
                if (entry + 1u < arrayLength(&changed)) {
                    atomicStore(&changed[entry + 1u], s);
                }
            }
            e = mix(e, edgeVersion | (info[0] << 8u));
            e = mix(e, (info[0] >> 24u) | (info[1] << 8u));
            if (i + 1u == params.edgesPerNode) {
                addToDigest(2u * digestBlocks() + (params.firstNode + n) / DIGEST_BLOCK_SIZE, e);
            }
            let signal = made.signal;
            if (signal.amount == 0 || signal.channel >= CHANNELS) {
                continue;
            }
            let receiver = getShardNodeIndex(destination);
            if (receiver != NOT_IN_SHARD && receiver < params.shardNodes) {
                atomicAdd(&nextInbox[receiver * CHANNELS + signal.channel], signal.amount);
                continue;
            }
            // A node of another shard. The outbox has room for every edge of the chunk, so
            // the guard only holds off a host that sized it wrongly.
            let record = atomicAdd(&outbox[0], 1u);
            if (record < params.outboxCapacity) {
                var to = destination;
                let at = 1u + record * OUTBOX_RECORD_SIZE;
                for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
                    atomicStore(&outbox[at + d], to[d]);
                }
                atomicStore(&outbox[at + DIMENSIONS_COUNT], signal.channel);
                atomicStore(&outbox[at + DIMENSIONS_COUNT + 1u], bitcast<u32>(signal.amount));
            }
        }
    }
}

// Copies the records of a batch of the edges `tick` listed in `changed` to `packed`: the
// entries `params.changedFirst ..` of the list, `params.changedCount` of them, one invocation
// per entry, which owns the words of its own record there. A record in `edges` may start inside
// a word and share words with its neighbours; in `packed` it starts a word, and the bytes after
// it in its last word are 0.
@compute @workgroup_size(WORKGROUP_SIZE)
fn gather(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    let k = gid.x + gid.y * groups.x * WORKGROUP_SIZE;
    let entry = params.changedFirst + k;
    if (k >= params.changedCount || entry >= atomicLoad(&changed[0]) || entry + 1u >= arrayLength(&changed)) {
        return;
    }
    let s = atomicLoad(&changed[entry + 1u]);
    let size = getEdgeSize();
    let stride = (size + 3u) / 4u;
    let start = s * size;
    for (var w = 0u; w < stride; w++) {
        var word = getEdgesU32(start + 4u * w);
        let left = size - 4u * w;
        if (left < 4u) {
            word &= (1u << (8u * left)) - 1u;
        }
        packed[k * stride + w] = word;
    }
}

// Adds the signals other shards sent in this tick to the inboxes: one invocation per record of
// `incoming`. The host leaves out records for nodes or channels this file doesn't have.
@compute @workgroup_size(WORKGROUP_SIZE)
fn deliver(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    let record = gid.x + gid.y * groups.x * WORKGROUP_SIZE;
    if (record >= params.incomingCount) {
        return;
    }
    let at = record * INCOMING_RECORD_SIZE;
    let receiver = incoming[at];
    let channel = incoming[at + 1u];
    if (receiver < params.shardNodes && channel < CHANNELS) {
        atomicAdd(&nextInbox[receiver * CHANNELS + channel], bitcast<i32>(incoming[at + 2u]));
    }
}

// Adds what the file's own edges sent in this tick to `digest`: one invocation per node of
// the file. The host runs it after every chunk of the tick and before `deliver`, so signals from
// other shards aren't in it: they are covered by the digest of the shard that sent them.
@compute @workgroup_size(WORKGROUP_SIZE)
fn seal(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    let n = gid.x + gid.y * groups.x * WORKGROUP_SIZE;
    if (n >= params.shardNodes) {
        return;
    }
    var h = mix(0x696E626Fu, n);
    for (var c = 0u; c < CHANNELS; c++) {
        h = mix(h, bitcast<u32>(atomicLoad(&nextInbox[n * CHANNELS + c])));
    }
    addToDigest(digestBlocks() + n / DIGEST_BLOCK_SIZE, h);
}
