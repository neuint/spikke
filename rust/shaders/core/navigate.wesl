// Reading and writing node and edge records, and moving through the space they live in.
//
// Node `n` is chunk-local: it counts from the chunk's first node, which is at
// `firstPosition`. Edge `s` is chunk-local too: edge `i` of node `n` is
// `s = n * edgesPerNode + i` (`getEdgeIndex`). Neither record stores where it is: a node's
// position and an edge's source node ("from") follow from their indices.
//
// Node records (17 bytes) aren't word-aligned, so neighbouring nodes share words: a write
// must only touch words its invocation owns. An edge record is 6 + 2·D bytes, by the number of
// dimensions (`getEdgeSize`); when that isn't a multiple of 4 (an odd D doesn't give one),
// edges share words with their neighbours too.
// The edges of four consecutive nodes always fill whole words.

import package::core::constants::{COORDINATE_SIZE, DIMENSIONS_COUNT, INCOMING_HEADS_START, INCOMING_LINK_SIZE, NODE_INFO_WORDS, NODE_SIZE, NODE_VERSION_SIZE, EDGE_INFO_SIZE, EDGE_VERSION_SIZE};
import package::core::structs::{NodeInfo, Position, EdgeInfo};
import package::core::bindings::{dimensions, edges, firstPosition, nodes, params, shardBounds, edgeTarget};

// What `getLocalNodeIndex` returns for a position outside the chunk.
const NOT_IN_CHUNK: u32 = 0xFFFFFFFFu;
// What `getShardNodeIndex` returns for a position outside the file.
const NOT_IN_SHARD: u32 = 0xFFFFFFFFu;

// Byte `index` of `nodes` (when `isNodes`) or `edges`, shifted left by `leftShift` bits.
fn getByte(index: u32, isNodes: bool, leftShift: u32) -> u32 {
    var word: u32;
    if (isNodes) {
        word = nodes[index / 4u];
    } else {
        word = edges[index / 4u];
    }
    let shift = (index % 4u) * 8u;
    return ((word >> shift) & 0xFFu) << leftShift;
}

fn getNodesByteLeftShift(index: u32, leftShift: u32) -> u32 {
    return getByte(index, true, leftShift);
}

fn getNodesByte(index: u32) -> u32 {
    return getByte(index, true, 0u);
}

fn getEdgesByteLeftShift(index: u32, leftShift: u32) -> u32 {
    return getByte(index, false, leftShift);
}

fn getEdgesByte(index: u32) -> u32 {
    return getByte(index, false, 0u);
}

// Little-endian u16 at byte `index` of `nodes`; it may straddle two words.
fn getNodesU16(index: u32) -> u32 {
    return getNodesByte(index) | getNodesByteLeftShift(index + 1u, 8u);
}

// Little-endian u16 at byte `index` of `edges`; it may straddle two words.
fn getEdgesU16(index: u32) -> u32 {
    return getEdgesByte(index) | getEdgesByteLeftShift(index + 1u, 8u);
}

// Little-endian u32 at byte `index` of `nodes`; it may straddle two words.
fn getNodesU32(index: u32) -> u32 {
    let at = index / 4u;
    let shift = (index % 4u) * 8u;
    if (shift == 0u) {
        return nodes[at];
    }
    return (nodes[at] >> shift) | (nodes[at + 1u] << (32u - shift));
}

// Little-endian u32 at byte `index` of `edges`; it may straddle two words.
fn getEdgesU32(index: u32) -> u32 {
    let at = index / 4u;
    let shift = (index % 4u) * 8u;
    if (shift == 0u) {
        return edges[at];
    }
    return (edges[at] >> shift) | (edges[at + 1u] << (32u - shift));
}

// Byte `byte` of `edgeTarget`.
fn getTargetsByte(byte: u32) -> u32 {
    return (edgeTarget[byte / 4u] >> ((byte % 4u) * 8u)) & 0xFFu;
}

// Little-endian u16 at byte `byte` of `edgeTarget`; it may straddle two words (an entry is
// `2·D + 12` bytes, so for an odd D every other one starts inside a word).
fn getTargetsU16(byte: u32) -> u32 {
    return getTargetsByte(byte) | (getTargetsByte(byte + 1u) << 8u);
}

// Little-endian u32 at byte `byte` of `edgeTarget`; it may straddle two words.
fn getTargetsU32(byte: u32) -> u32 {
    let at = byte / 4u;
    let shift = (byte % 4u) * 8u;
    if (shift == 0u) {
        return edgeTarget[at];
    }
    return (edgeTarget[at] >> shift) | (edgeTarget[at + 1u] << (32u - shift));
}

// The byte of the first entry of the list of node `record` of the file (its index in the
// file, not in the space), 0 for an empty list: the low word of its head. `edgeTarget` holds
// the view of the chunk's lists alone, so the head is that of the record within the chunk, and
// the byte is one of the view.
fn getIncomingHead(record: u32) -> u32 {
    return getTargetsU32(INCOMING_HEADS_START + INCOMING_LINK_SIZE * (record - params.firstNode));
}

// `word` with its byte at `index % 4` replaced by the low 8 bits of `value`.
fn withByte(word: u32, index: u32, value: u32) -> u32 {
    let shift = (index % 4u) * 8u;
    return (word & ~(0xFFu << shift)) | ((value & 0xFFu) << shift);
}

// Sets byte `index` of `nodes` to the low 8 bits of `value`. A read-modify-write of the whole
// word: the calling invocation must own every byte of that word.
fn setNodesByte(index: u32, value: u32) {
    nodes[index / 4u] = withByte(nodes[index / 4u], index, value);
}

// Sets byte `index` of `edges` to the low 8 bits of `value`; the same rule as `setNodesByte`.
fn setEdgesByte(index: u32, value: u32) {
    edges[index / 4u] = withByte(edges[index / 4u], index, value);
}

// Sets the four bytes at byte `index` of `nodes` to `value`, little-endian. A read-modify-write
// of the one or two words they are in: the calling invocation must own every byte of them.
fn setNodesU32(index: u32, value: u32) {
    let at = index / 4u;
    let shift = (index % 4u) * 8u;
    if (shift == 0u) {
        nodes[at] = value;
        return;
    }
    // The bytes before `index` in the first word and those after the four in the second stay.
    let before = (1u << shift) - 1u;
    nodes[at] = (nodes[at] & before) | (value << shift);
    nodes[at + 1u] = (nodes[at + 1u] & ~before) | (value >> (32u - shift));
}

// Sets the four bytes at byte `index` of `edges` to `value`; the same rule as `setNodesU32`.
fn setEdgesU32(index: u32, value: u32) {
    let at = index / 4u;
    let shift = (index % 4u) * 8u;
    if (shift == 0u) {
        edges[at] = value;
        return;
    }
    let before = (1u << shift) - 1u;
    edges[at] = (edges[at] & before) | (value << shift);
    edges[at + 1u] = (edges[at + 1u] & ~before) | (value >> (32u - shift));
}

// Position of the chunk's first node, as a `Position` value. Copied coordinate by coordinate:
// naga's Metal backend can't pass the storage array itself where a `Position` is expected.
fn getFirstPosition() -> Position {
    var position: Position;
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        position[d] = firstPosition[d];
    }
    return position;
}

// Version byte of chunk-local node `n`: which kind of node it is.
fn getNodeVersion(n: u32) -> u32 {
    return getNodesByte(n * NODE_SIZE);
}

// Sets the version byte of chunk-local node `n` (low 8 bits of `version`). The invocation
// must own the word it is in (see `setNodesByte`).
fn setNodeVersion(n: u32, version: u32) {
    setNodesByte(n * NODE_SIZE, version);
}

// Info bytes of chunk-local node `n`, four to a word (they are whole words).
fn getNodeInfo(n: u32) -> NodeInfo {
    let start = n * NODE_SIZE + NODE_VERSION_SIZE;
    var info: NodeInfo;
    for (var k = 0u; k < NODE_INFO_WORDS; k++) {
        info[k] = getNodesU32(start + 4u * k);
    }
    return info;
}

// Position of chunk-local node `n`, from its index (it isn't stored).
fn getNodePosition(n: u32) -> Position {
    return positionAfter(getFirstPosition(), n);
}

// Chunk-local index of edge `i` of chunk-local node `n`.
fn getEdgeIndex(n: u32, i: u32) -> u32 {
    return n * params.edgesPerNode + i;
}

// Chunk-local index of the node edge `s` comes from.
fn getEdgeNode(s: u32) -> u32 {
    return s / params.edgesPerNode;
}

// Position of the node edge `s` comes from ("from"), from its index (it isn't stored).
fn getEdgeFrom(s: u32) -> Position {
    return getNodePosition(getEdgeNode(s));
}

// Bytes of an edge's "to": a coordinate for each dimension the space uses.
fn getEdgeToSize() -> u32 {
    return params.dimensionCount * COORDINATE_SIZE;
}

// Bytes of one edge record: version, "to" and info.
fn getEdgeSize() -> u32 {
    return EDGE_VERSION_SIZE + getEdgeToSize() + EDGE_INFO_SIZE;
}

// Version byte of edge `s`: which kind of edge it is.
fn getEdgeVersion(s: u32) -> u32 {
    return getEdgesByte(s * getEdgeSize());
}

// Sets the version byte of edge `s` (low 8 bits of `version`). The invocation must own
// the word it is in (see `setEdgesByte`): it does when it owns four consecutive nodes, counted
// from a multiple of four, and `s` belongs to one of them.
fn setEdgeVersion(s: u32, version: u32) {
    setEdgesByte(s * getEdgeSize(), version);
}

// Position of the node edge `s` leads to ("to"). The coordinates of the dimensions the
// space doesn't use aren't stored: they are 0.
fn getEdgeTo(s: u32) -> Position {
    let start = s * getEdgeSize() + EDGE_VERSION_SIZE;
    var position: Position;
    for (var d = 0u; d < params.dimensionCount; d++) {
        position[d] = getEdgesU16(start + d * COORDINATE_SIZE);
    }
    return position;
}

// Info bytes of edge `s`, four to a word: the whole words first, then the bytes left over,
// which leave the rest of the last word 0.
fn getEdgeInfo(s: u32) -> EdgeInfo {
    let start = s * getEdgeSize() + EDGE_VERSION_SIZE + getEdgeToSize();
    var info: EdgeInfo;
    for (var k = 0u; k < EDGE_INFO_SIZE / 4u; k++) {
        info[k] = getEdgesU32(start + 4u * k);
    }
    for (var b = EDGE_INFO_SIZE - EDGE_INFO_SIZE % 4u; b < EDGE_INFO_SIZE; b++) {
        info[b / 4u] |= getEdgesByteLeftShift(start + b, (b % 4u) * 8u);
    }
    return info;
}

// Index in the whole graph of the node at `position`, modulo 2^32 (graphs can have more
// nodes than a u32 counts; differences of two indices are still exact when they fit).
fn getNodeIndex(position: Position) -> u32 {
    var digits = position;
    var index = 0u;
    var stride = 1u;
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        index += digits[d] * stride;
        stride *= dimensions[d];
    }
    return index;
}

// Position `steps` nodes after `start`: a mixed-radix addition with carries. Past the last
// node of the space it wraps around to the first.
fn positionAfter(start: Position, steps: u32) -> Position {
    var position = start;
    var carry = steps;
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        let size = dimensions[d];
        // Coordinates are below 65 536, so the sum can't overflow.
        let total = position[d] + carry % size;
        position[d] = total % size;
        carry = carry / size + total / size;
    }
    return position;
}

// Whether `a` comes at or before `b` in node order (the highest dimension decides first).
fn isAtOrBefore(a: Position, b: Position) -> bool {
    var left = a;
    var right = b;
    for (var k = 0u; k < DIMENSIONS_COUNT; k++) {
        let d = DIMENSIONS_COUNT - 1u - k;
        if (left[d] != right[d]) {
            return left[d] < right[d];
        }
    }
    return true;
}

// Chunk-local index of the node at `position`, or `NOT_IN_CHUNK` when the current chunk
// doesn't hold it.
fn getLocalNodeIndex(position: Position) -> u32 {
    if (params.nodeCount == 0u) {
        return NOT_IN_CHUNK;
    }
    let first = getFirstPosition();
    let last = positionAfter(first, params.nodeCount - 1u);
    if (!isAtOrBefore(first, position) || !isAtOrBefore(position, last)) {
        return NOT_IN_CHUNK;
    }
    // In the chunk, so the true difference is below `nodeCount` and the u32 one is exact.
    return getNodeIndex(position) - getNodeIndex(first);
}

// Sets the info bytes of chunk-local node `n`. The invocation must own the words they are in
// (see `setNodesByte`).
fn setNodeInfo(n: u32, info: NodeInfo) {
    let start = n * NODE_SIZE + NODE_VERSION_SIZE;
    var words = info;
    for (var k = 0u; k < NODE_INFO_WORDS; k++) {
        setNodesU32(start + 4u * k, words[k]);
    }
}

// Sets the position of the node edge `s` leads to. Only the coordinates of the dimensions
// the space uses are stored. The invocation must own the words they are in (see
// `setEdgeVersion`).
fn setEdgeTo(s: u32, position: Position) {
    let start = s * getEdgeSize() + EDGE_VERSION_SIZE;
    var coordinates = position;
    for (var d = 0u; d < params.dimensionCount; d++) {
        setEdgesByte(start + d * COORDINATE_SIZE, coordinates[d]);
        setEdgesByte(start + d * COORDINATE_SIZE + 1u, coordinates[d] >> 8u);
    }
}

// Sets the info bytes of edge `s`; the same rule as `setEdgeTo`. Of the last word only
// the bytes the record has are written: what `info` holds above them is dropped.
fn setEdgeInfo(s: u32, info: EdgeInfo) {
    let start = s * getEdgeSize() + EDGE_VERSION_SIZE + getEdgeToSize();
    var words = info;
    for (var k = 0u; k < EDGE_INFO_SIZE / 4u; k++) {
        setEdgesU32(start + 4u * k, words[k]);
    }
    for (var b = EDGE_INFO_SIZE - EDGE_INFO_SIZE % 4u; b < EDGE_INFO_SIZE; b++) {
        setEdgesByte(start + b, words[b / 4u] >> ((b % 4u) * 8u));
    }
}

// Index within the file (the shard) of the node at `position`: where its inbox values are.
// `NOT_IN_SHARD` when the file doesn't hold it, or when `position` isn't in the space.
fn getShardNodeIndex(position: Position) -> u32 {
    var first: Position;
    var last: Position;
    var wanted = position;
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        first[d] = shardBounds[d];
        last[d] = shardBounds[DIMENSIONS_COUNT + d];
        if (wanted[d] >= dimensions[d]) {
            return NOT_IN_SHARD;
        }
    }
    if (!isAtOrBefore(first, position) || !isAtOrBefore(position, last)) {
        return NOT_IN_SHARD;
    }
    // In the shard, so the true difference is below `shardNodes` and the u32 one is exact.
    return getNodeIndex(position) - getNodeIndex(first);
}
