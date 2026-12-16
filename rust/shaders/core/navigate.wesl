// Reading and writing neuron and synapse records, and moving through the space they live in.
//
// Neuron `n` is chunk-local: it counts from the chunk's first neuron, which is at
// `firstPosition`. Synapse `s` is chunk-local too: synapse `i` of neuron `n` is
// `s = n * edgesPerNode + i` (`getSynapseIndex`). Neither record stores where it is: a neuron's
// position and a synapse's source neuron ("from") follow from their indices.
//
// Neuron records (17 bytes) aren't word-aligned, so neighbouring neurons share words: a write
// must only touch words its invocation owns. A synapse record is 6 + 2·D bytes, by the number of
// dimensions (`getSynapseSize`); when that isn't a multiple of 4 (an odd D doesn't give one),
// synapses share words with their neighbours too.
// The synapses of four consecutive neurons always fill whole words.

import package::core::constants::{COORDINATE_SIZE, DIMENSIONS_COUNT, INCOMING_HEADS_START, INCOMING_LINK_SIZE, NEURON_INFO_WORDS, NEURON_SIZE, NEURON_VERSION_SIZE, SYNAPSE_INFO_SIZE, SYNAPSE_VERSION_SIZE};
import package::core::structs::{NeuronInfo, Position, SynapseInfo};
import package::core::bindings::{dimensions, edges, firstPosition, nodes, params, shardBounds, synapseTarget};

// What `getLocalNeuronIndex` returns for a position outside the chunk.
const NOT_IN_CHUNK: u32 = 0xFFFFFFFFu;
// What `getShardNeuronIndex` returns for a position outside the file.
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

// Byte `byte` of `synapseTarget`.
fn getTargetsByte(byte: u32) -> u32 {
    return (synapseTarget[byte / 4u] >> ((byte % 4u) * 8u)) & 0xFFu;
}

// Little-endian u16 at byte `byte` of `synapseTarget`; it may straddle two words (an entry is
// `2·D + 12` bytes, so for an odd D every other one starts inside a word).
fn getTargetsU16(byte: u32) -> u32 {
    return getTargetsByte(byte) | (getTargetsByte(byte + 1u) << 8u);
}

// Little-endian u32 at byte `byte` of `synapseTarget`; it may straddle two words.
fn getTargetsU32(byte: u32) -> u32 {
    let at = byte / 4u;
    let shift = (byte % 4u) * 8u;
    if (shift == 0u) {
        return synapseTarget[at];
    }
    return (synapseTarget[at] >> shift) | (synapseTarget[at + 1u] << (32u - shift));
}

// The byte of the first entry of the list of neuron `record` of the file (its index in the
// file, not in the space), 0 for an empty list: the low word of its head. `synapseTarget` holds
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

// Position of the chunk's first neuron, as a `Position` value. Copied coordinate by coordinate:
// naga's Metal backend can't pass the storage array itself where a `Position` is expected.
fn getFirstPosition() -> Position {
    var position: Position;
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        position[d] = firstPosition[d];
    }
    return position;
}

// Version byte of chunk-local neuron `n`: which kind of neuron it is.
fn getNeuronVersion(n: u32) -> u32 {
    return getNodesByte(n * NEURON_SIZE);
}

// Sets the version byte of chunk-local neuron `n` (low 8 bits of `version`). The invocation
// must own the word it is in (see `setNodesByte`).
fn setNeuronVersion(n: u32, version: u32) {
    setNodesByte(n * NEURON_SIZE, version);
}

// Info bytes of chunk-local neuron `n`, four to a word (they are whole words).
fn getNeuronInfo(n: u32) -> NeuronInfo {
    let start = n * NEURON_SIZE + NEURON_VERSION_SIZE;
    var info: NeuronInfo;
    for (var k = 0u; k < NEURON_INFO_WORDS; k++) {
        info[k] = getNodesU32(start + 4u * k);
    }
    return info;
}

// Position of chunk-local neuron `n`, from its index (it isn't stored).
fn getNeuronPosition(n: u32) -> Position {
    return positionAfter(getFirstPosition(), n);
}

// Chunk-local index of synapse `i` of chunk-local neuron `n`.
fn getSynapseIndex(n: u32, i: u32) -> u32 {
    return n * params.edgesPerNode + i;
}

// Chunk-local index of the neuron synapse `s` comes from.
fn getSynapseNeuron(s: u32) -> u32 {
    return s / params.edgesPerNode;
}

// Position of the neuron synapse `s` comes from ("from"), from its index (it isn't stored).
fn getSynapseFrom(s: u32) -> Position {
    return getNeuronPosition(getSynapseNeuron(s));
}

// Bytes of a synapse's "to": a coordinate for each dimension the space uses.
fn getSynapseToSize() -> u32 {
    return params.dimensionCount * COORDINATE_SIZE;
}

// Bytes of one synapse record: version, "to" and info.
fn getSynapseSize() -> u32 {
    return SYNAPSE_VERSION_SIZE + getSynapseToSize() + SYNAPSE_INFO_SIZE;
}

// Version byte of synapse `s`: which kind of synapse it is.
fn getSynapseVersion(s: u32) -> u32 {
    return getEdgesByte(s * getSynapseSize());
}

// Sets the version byte of synapse `s` (low 8 bits of `version`). The invocation must own
// the word it is in (see `setEdgesByte`): it does when it owns four consecutive neurons, counted
// from a multiple of four, and `s` belongs to one of them.
fn setSynapseVersion(s: u32, version: u32) {
    setEdgesByte(s * getSynapseSize(), version);
}

// Position of the neuron synapse `s` leads to ("to"). The coordinates of the dimensions the
// space doesn't use aren't stored: they are 0.
fn getSynapseTo(s: u32) -> Position {
    let start = s * getSynapseSize() + SYNAPSE_VERSION_SIZE;
    var position: Position;
    for (var d = 0u; d < params.dimensionCount; d++) {
        position[d] = getEdgesU16(start + d * COORDINATE_SIZE);
    }
    return position;
}

// Info bytes of synapse `s`, four to a word: the whole words first, then the bytes left over,
// which leave the rest of the last word 0.
fn getSynapseInfo(s: u32) -> SynapseInfo {
    let start = s * getSynapseSize() + SYNAPSE_VERSION_SIZE + getSynapseToSize();
    var info: SynapseInfo;
    for (var k = 0u; k < SYNAPSE_INFO_SIZE / 4u; k++) {
        info[k] = getEdgesU32(start + 4u * k);
    }
    for (var b = SYNAPSE_INFO_SIZE - SYNAPSE_INFO_SIZE % 4u; b < SYNAPSE_INFO_SIZE; b++) {
        info[b / 4u] |= getEdgesByteLeftShift(start + b, (b % 4u) * 8u);
    }
    return info;
}

// Index in the whole graph of the neuron at `position`, modulo 2^32 (graphs can have more
// neurons than a u32 counts; differences of two indices are still exact when they fit).
fn getNeuronIndex(position: Position) -> u32 {
    var digits = position;
    var index = 0u;
    var stride = 1u;
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        index += digits[d] * stride;
        stride *= dimensions[d];
    }
    return index;
}

// Position `steps` neurons after `start`: a mixed-radix addition with carries. Past the last
// neuron of the space it wraps around to the first.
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

// Whether `a` comes at or before `b` in neuron order (the highest dimension decides first).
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

// Chunk-local index of the neuron at `position`, or `NOT_IN_CHUNK` when the current chunk
// doesn't hold it.
fn getLocalNeuronIndex(position: Position) -> u32 {
    if (params.nodeCount == 0u) {
        return NOT_IN_CHUNK;
    }
    let first = getFirstPosition();
    let last = positionAfter(first, params.nodeCount - 1u);
    if (!isAtOrBefore(first, position) || !isAtOrBefore(position, last)) {
        return NOT_IN_CHUNK;
    }
    // In the chunk, so the true difference is below `nodeCount` and the u32 one is exact.
    return getNeuronIndex(position) - getNeuronIndex(first);
}

// Sets the info bytes of chunk-local neuron `n`. The invocation must own the words they are in
// (see `setNodesByte`).
fn setNeuronInfo(n: u32, info: NeuronInfo) {
    let start = n * NEURON_SIZE + NEURON_VERSION_SIZE;
    var words = info;
    for (var k = 0u; k < NEURON_INFO_WORDS; k++) {
        setNodesU32(start + 4u * k, words[k]);
    }
}

// Sets the position of the neuron synapse `s` leads to. Only the coordinates of the dimensions
// the space uses are stored. The invocation must own the words they are in (see
// `setSynapseVersion`).
fn setSynapseTo(s: u32, position: Position) {
    let start = s * getSynapseSize() + SYNAPSE_VERSION_SIZE;
    var coordinates = position;
    for (var d = 0u; d < params.dimensionCount; d++) {
        setEdgesByte(start + d * COORDINATE_SIZE, coordinates[d]);
        setEdgesByte(start + d * COORDINATE_SIZE + 1u, coordinates[d] >> 8u);
    }
}

// Sets the info bytes of synapse `s`; the same rule as `setSynapseTo`. Of the last word only
// the bytes the record has are written: what `info` holds above them is dropped.
fn setSynapseInfo(s: u32, info: SynapseInfo) {
    let start = s * getSynapseSize() + SYNAPSE_VERSION_SIZE + getSynapseToSize();
    var words = info;
    for (var k = 0u; k < SYNAPSE_INFO_SIZE / 4u; k++) {
        setEdgesU32(start + 4u * k, words[k]);
    }
    for (var b = SYNAPSE_INFO_SIZE - SYNAPSE_INFO_SIZE % 4u; b < SYNAPSE_INFO_SIZE; b++) {
        setEdgesByte(start + b, words[b / 4u] >> ((b % 4u) * 8u));
    }
}

// Index within the file (the shard) of the neuron at `position`: where its inbox values are.
// `NOT_IN_SHARD` when the file doesn't hold it, or when `position` isn't in the space.
fn getShardNeuronIndex(position: Position) -> u32 {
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
    return getNeuronIndex(position) - getNeuronIndex(first);
}
