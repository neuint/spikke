// Record layout of the graph file's node and edge sections. Must match
// `src/domain/format`; the `constants` shader test checks that it does.
//
// A node's position isn't stored: it follows from the node's index (see `bindings.wesl`).
// Likewise an edge's source node follows from the edge's index: edge `s` belongs to
// node `s / edgesPerNode`.

// Number of dimensions the space uses. The host compiles the shader for the file it runs and
// puts the file's number here (`Model::wgsl_for` in `src/domain/model` replaces this line, which
// must stay exactly as it is); 5 is what `build.rs` and the shader tests compile with.
const DIMENSIONS_COUNT: u32 = 5u;
// Bytes of one coordinate, a little-endian u16: dimension sizes are at most 65 536.
const COORDINATE_SIZE: u32 = 2u;
// Node record: version byte, then info bytes.
const NODE_VERSION_SIZE: u32 = 1u;
const NODE_INFO_SIZE: u32 = 16u;
const NODE_SIZE: u32 = NODE_VERSION_SIZE + NODE_INFO_SIZE;
// Words a model holds a node's info in (`NodeInfo`): four bytes to a word.
const NODE_INFO_WORDS: u32 = (NODE_INFO_SIZE + 3u) / 4u;

// Edge record: version byte, the position of the node it leads to ("to"), then info bytes.
// "To" holds a coordinate for each dimension the space uses (`params.dimensionCount`), so the
// record's size isn't a constant: see `getEdgeSize` in `navigate.wesl`.
const EDGE_VERSION_SIZE: u32 = 1u;
const EDGE_INFO_SIZE: u32 = 5u;
// Words a model holds an edge's info in (`EdgeInfo`): the last has only the fifth byte.
const EDGE_INFO_WORDS: u32 = (EDGE_INFO_SIZE + 3u) / 4u;

// The `edgeTarget` section (see `src/domain/edge_target`): a u64 "first empty byte", a u64
// head for each node of the file, then entries of the source's coordinates (a u16 each, as in
// an edge's "to"), the edge's index (u32) and a u64 link to the next entry of the list, 0
// for the last. Every value is little-endian. The GPU holds a view of it, the same layout made
// for the nodes of one chunk (the u64 its length, then a head for each of them), which is less
// than 4 GiB, so the shader reads only the low word of a link. Must match `HEADS_START`,
// `NO_INDEX` and `entry_bytes` there.
const INCOMING_HEADS_START: u32 = 8u;
const INCOMING_INDEX_SIZE: u32 = 4u;
const INCOMING_LINK_SIZE: u32 = 8u;
// The index of an entry added by `connect`: an edge its source has no record for.
const NO_INDEX: u32 = 0xFFFFFFFFu;

// Words of one outbox record: the receiver's position, a word per coordinate, then the channel
// and the amount. Must match `outbox_record_words` in `src/engine/chunk_processor`.
const OUTBOX_RECORD_SIZE: u32 = DIMENSIONS_COUNT + 2u;
// Words of one record of the edit outbox (`edits`): the position of the edge's source, its
// index, the flags (1: set the info, 2: set the destination), the two info words, the
// destination's position, the index in the file of the node that asked, and `k`. Must match
// `record_words` in `src/domain/edit.rs`.
const EDIT_RECORD_SIZE: u32 = 2u * DIMENSIONS_COUNT + 6u;
// Words of one record of the connect outbox (`connects`): the destination's position, then the
// index in the file of the node that asked. Must match `connect_record_words` in
// `src/engine/chunk_processor`.
const CONNECT_RECORD_SIZE: u32 = DIMENSIONS_COUNT + 1u;
// Words of one record of `incoming`: the receiver's index in the file, the channel, the amount.
const INCOMING_RECORD_SIZE: u32 = 3u;

// Nodes whose state is summed into one block of `digest`, and the words of one sum. Must match
// `BLOCK_NODES` and `BLOCK_WORDS` in `src/domain/digest.rs`.
const DIGEST_BLOCK_SIZE: u32 = 1024u;
const DIGEST_WORDS: u32 = 4u;

// Nodes one invocation of `create` or `tick` handles. Four 17-byte node records are 17 whole words, and
// the edge records of four nodes are whole words whatever an edge's size (6 + 2·D bytes),
// so no two invocations write the same word and plain (non-atomic) writes don't race.
const NODES_PER_INVOCATION: u32 = 4u;
