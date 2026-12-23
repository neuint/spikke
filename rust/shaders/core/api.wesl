// What a model is written with: the byte helpers for info, and deterministic random numbers.
//
// A model is one module, `model.wesl`, that declares:
//
//   const CHANNELS: u32 = 1u;                  // inbox values per node, 1 to 16
//   fn initNode(context: NodeContext) -> NodeInfo
//   fn initEdge(context: EdgeContext) -> EdgeInit
//   fn node(info: NodeInfo, inbox: array<i32, CHANNELS>, context: NodeContext) -> NodeResult
//   fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult
//
// `initNode` and `initEdge` run once, when the network is created. In every tick `node`
// runs for every node, with what it was sent in the tick before; then `edge` runs for every
// edge of every node, whatever its output: `node` is the node's new info and `output`
// its output in this tick, and `info` and `context` are the edge as it was when the tick
// began. It returns what the edge sends now, and its info and destination from the next tick
// on. The four functions must be pure: the same arguments give the same result, on every
// machine. Use integers; floats differ between GPUs.
//
// A model may also edit any edge of the network, by declaring:
//
//   const CHANGES: u32 = 2u;                   // edits a node may ask for in a tick, 1 to 16
//   fn change(info: NodeInfo, output: u32, context: NodeContext, k: u32) -> EdgeChange
//
// See `changing.wesl` for when it runs and `EdgeChange` in `structs.wesl` for what it does.
// And it may add an edge of each node's own in every tick, by declaring:
//
//   fn connect(info: NodeInfo, output: u32, context: NodeContext) -> Connection
//
// See `connecting.wesl` for when it runs and `Connection` in `structs.wesl` for what it does.
//
// `node` and `change` may read which edges lead to their node (`NodeContext`): start
// at `context.firstIncoming`, read `incomingSource(at)` and `incomingIndex(at)`, then
// `at = nextIncoming(at)`, until `at` is 0. The bytes of the entries are those of the view of
// the chunk's lists, which differ by tier and chunk size, and hold for one tick only: a barrier
// may compact the lists and move every entry. So a list position is a cursor that holds only
// within the tick and for the node that read it: keep it in no info or output, and do no
// arithmetic on it other than passing it to the helpers below, or a run's bytes differ by tier.

import package::core::constants::{COORDINATE_SIZE, DIMENSIONS_COUNT, INCOMING_INDEX_SIZE};
import package::core::structs::{NodeInfo, Position, EdgeInfo};
import package::core::bindings::{dimensions, params};
import package::core::navigate::{getEdgeToSize, getTargetsU16, getTargetsU32};

// Mixes `b` into `a`: every bit of either changes about half the bits of the result.
fn mix(a: u32, b: u32) -> u32 {
    var h = a ^ (b * 0x9E3779B9u + 0x7F4A7C15u);
    h ^= h >> 16u;
    h *= 0x85EBCA6Bu;
    h ^= h >> 13u;
    h *= 0xC2B2AE35u;
    h ^= h >> 16u;
    return h;
}

// A number that looks random and depends only on `seed` (a context's) and `salt`: use a
// different salt for each number a function needs.
fn random(seed: u32, salt: u32) -> u32 {
    return mix(mix(seed, 0x5BD1E995u), salt);
}

// A position of the space picked by `random`.
fn randomPosition(seed: u32, salt: u32) -> Position {
    var position: Position;
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        position[d] = random(seed, salt * DIMENSIONS_COUNT + d) % dimensions[d];
    }
    return position;
}

// Size of dimension `d` of the space; 1 for a dimension the space doesn't have.
fn getDimensionSize(d: u32) -> u32 {
    if (d < DIMENSIONS_COUNT) {
        return dimensions[d];
    }
    return 1u;
}

// A `Position` has a coordinate for each dimension of the space the model runs in, so
// `position[2]` doesn't compile in a sheet. These two read and write a coordinate of any
// dimension: one the space doesn't have reads as 0 and isn't written, so a model can be
// written for more dimensions than the space it runs in.
fn getCoordinate(position: Position, d: u32) -> u32 {
    if (d < DIMENSIONS_COUNT) {
        return position[d];
    }
    return 0u;
}

fn setCoordinate(position: ptr<function, Position>, d: u32, value: u32) {
    if (d < DIMENSIONS_COUNT) {
        (*position)[d] = value;
    }
}

// A node's info is four words and an edge's two, four bytes to a word (`NodeInfo` and
// `EdgeInfo` in `structs.wesl`): use a word as it is (`info[1]` is the u32 in bytes 4..8), or
// read and write single bytes and integers at any byte with the functions below.

// Little-endian i32 in bytes `at..at + 4` of a node's info; it may straddle two words.
fn getNodeI32(info: NodeInfo, at: u32) -> i32 {
    var words = info;
    let shift = (at % 4u) * 8u;
    if (shift == 0u) {
        return bitcast<i32>(words[at / 4u]);
    }
    return bitcast<i32>((words[at / 4u] >> shift) | (words[at / 4u + 1u] << (32u - shift)));
}

// Writes `value` as a little-endian i32 into bytes `at..at + 4` of a node's info.
fn setNodeI32(info: ptr<function, NodeInfo>, at: u32, value: i32) {
    let bits = bitcast<u32>(value);
    let shift = (at % 4u) * 8u;
    if (shift == 0u) {
        (*info)[at / 4u] = bits;
        return;
    }
    // The bytes before `at` in the first word and those after the four in the second stay.
    let before = (1u << shift) - 1u;
    (*info)[at / 4u] = ((*info)[at / 4u] & before) | (bits << shift);
    (*info)[at / 4u + 1u] = ((*info)[at / 4u + 1u] & ~before) | (bits >> (32u - shift));
}

// Byte `at` of a node's info.
fn getNodeU8(info: NodeInfo, at: u32) -> u32 {
    var words = info;
    return (words[at / 4u] >> ((at % 4u) * 8u)) & 0xFFu;
}

// Sets byte `at` of a node's info to the low 8 bits of `value`.
fn setNodeU8(info: ptr<function, NodeInfo>, at: u32, value: u32) {
    let shift = (at % 4u) * 8u;
    (*info)[at / 4u] = ((*info)[at / 4u] & ~(0xFFu << shift)) | ((value & 0xFFu) << shift);
}

// Little-endian i16 in bytes `at..at + 2` of an edge's info.
fn getEdgeI16(info: EdgeInfo, at: u32) -> i32 {
    let bits = getEdgeU8(info, at) | (getEdgeU8(info, at + 1u) << 8u);
    // Sign-extends the 16 bits.
    return bitcast<i32>(bits << 16u) >> 16u;
}

// Writes `value` as a little-endian i16 into bytes `at..at + 2` of an edge's info.
fn setEdgeI16(info: ptr<function, EdgeInfo>, at: u32, value: i32) {
    let bits = bitcast<u32>(value);
    setEdgeU8(info, at, bits);
    setEdgeU8(info, at + 1u, bits >> 8u);
}

// Byte `at` of an edge's info.
fn getEdgeU8(info: EdgeInfo, at: u32) -> u32 {
    var words = info;
    return (words[at / 4u] >> ((at % 4u) * 8u)) & 0xFFu;
}

// Sets byte `at` of an edge's info to the low 8 bits of `value`.
fn setEdgeU8(info: ptr<function, EdgeInfo>, at: u32, value: u32) {
    let shift = (at % 4u) * 8u;
    (*info)[at / 4u] = ((*info)[at / 4u] & ~(0xFFu << shift)) | ((value & 0xFFu) << shift);
}

// The list of the edges that lead to a node, as the tick began: `at` is the byte of one of
// its entries, from `NodeContext.firstIncoming` or `nextIncoming`. A cursor for this tick and
// this node only, whose value differs by tier and chunk: keep it in no info or output, and do
// nothing with it but pass it to `nextIncoming`, `incomingSource` and `incomingIndex`.

// The byte of the entry after the one at `at` in its list; 0 at the end of the list.
fn nextIncoming(at: u32) -> u32 {
    // The low word of the link: a view fits one binding, less than 4 GiB.
    return getTargetsU32(at + getEdgeToSize() + INCOMING_INDEX_SIZE);
}

// The node the edge of the entry at `at` comes from.
fn incomingSource(at: u32) -> Position {
    var position: Position;
    for (var d = 0u; d < params.dimensionCount; d++) {
        position[d] = getTargetsU16(at + d * COORDINATE_SIZE);
    }
    return position;
}

// Which of its source's edges the entry at `at` is, from 0; `NO_INDEX` (`constants.wesl`)
// for one added by `connect`.
fn incomingIndex(at: u32) -> u32 {
    return getTargetsU32(at + getEdgeToSize());
}
