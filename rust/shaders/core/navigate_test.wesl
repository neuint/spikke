// Test entry points for the helpers in `navigate.wesl` and the info helpers of `api.wesl`,
// driven by `src/engine/shader_tests`. Each
// invocation `i` runs case `i`: it reads its input from `cases` and writes its output to
// `results`, which the host compares with its own computation.

import package::core::constants::{COORDINATE_SIZE, DIMENSIONS_COUNT, NODE_INFO_SIZE, NODE_INFO_WORDS, NODE_SIZE, NODE_VERSION_SIZE, NODES_PER_INVOCATION, NO_INDEX, EDGE_INFO_SIZE, EDGE_INFO_WORDS, EDGE_VERSION_SIZE};
import package::core::structs::{NodeInfo, Position, EdgeInfo};
import package::core::api::{getNodeI32, getNodeU8, getEdgeI16, getEdgeU8, incomingIndex, incomingSource, nextIncoming, setNodeI32, setNodeU8, setEdgeI16, setEdgeU8};
import package::core::bindings::{dimensions, edges, firstPosition, nodes, params, edgeTarget};
import package::core::navigate::{getEdgesByte, getEdgesU16, getEdgesU32, getIncomingHead, getLocalNodeIndex, getNodeIndex, getNodeInfo, getNodePosition, getNodeVersion, getNodesByte, getNodesU16, getNodesU32, getEdgeFrom, getEdgeInfo, getEdgeNode, getEdgeSize, getEdgeTo, getEdgeToSize, getEdgeVersion, positionAfter, setEdgesByte, setEdgesU32, setNodeInfo, setNodeVersion, setNodesByte, setNodesU32, setEdgeInfo, setEdgeVersion};

@group(0) @binding(5) var<storage, read> cases: array<u32>;
@group(0) @binding(6) var<storage, read_write> results: array<u32>;

// Uses every binding but `edgeTarget`, so all entry points share one layout and the host can
// bind buffers 0..=6 to each of them; it binds 16 as well to the one that reads that.
fn useAllBindings() {
    _ = arrayLength(&nodes);
    _ = arrayLength(&edges);
    _ = params.nodeCount;
    _ = dimensions[0];
    _ = firstPosition[0];
    _ = arrayLength(&cases);
    _ = arrayLength(&results);
}

// The position stored at word `start` of `cases`.
fn casePosition(start: u32) -> Position {
    var position: Position;
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        position[d] = cases[start + d];
    }
    return position;
}

// Stores `position` at word `start` of `results`.
fn storePosition(start: u32, position: Position) {
    var digits = position;
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        results[start + d] = digits[d];
    }
}

// The layout constants, so the host can check them against its own.
@compute @workgroup_size(1)
fn constants() {
    useAllBindings();
    results[0] = DIMENSIONS_COUNT;
    results[1] = COORDINATE_SIZE;
    results[2] = NODE_VERSION_SIZE;
    results[3] = NODE_INFO_SIZE;
    results[4] = NODE_SIZE;
    results[5] = EDGE_VERSION_SIZE;
    results[6] = EDGE_INFO_SIZE;
    results[7] = NODES_PER_INVOCATION;
    // These two follow from `params.dimensionCount`.
    results[8] = getEdgeToSize();
    results[9] = getEdgeSize();
    results[10] = NODE_INFO_WORDS;
    results[11] = EDGE_INFO_WORDS;
    results[12] = NO_INDEX;
}

// Case `i`: byte `i`, the u16 at byte `i` and the u32 at byte `i` of both `nodes` and `edges`
// (6 results).
@compute @workgroup_size(64)
fn readBytes(@builtin(global_invocation_id) gid: vec3<u32>) {
    useAllBindings();
    let i = gid.x;
    if (i >= arrayLength(&results) / 6u) {
        return;
    }
    results[6u * i] = getNodesByte(i);
    results[6u * i + 1u] = getEdgesByte(i);
    results[6u * i + 2u] = getNodesU16(i);
    results[6u * i + 3u] = getEdgesU16(i);
    results[6u * i + 4u] = getNodesU32(i);
    results[6u * i + 5u] = getEdgesU32(i);
}

// Case `i`: a position (5 words) → its node index (1 result).
@compute @workgroup_size(64)
fn nodeIndex(@builtin(global_invocation_id) gid: vec3<u32>) {
    useAllBindings();
    let i = gid.x;
    if (i >= arrayLength(&results)) {
        return;
    }
    results[i] = getNodeIndex(casePosition(DIMENSIONS_COUNT * i));
}

// Case `i`: a start position and a step count (6 words) → the position that many nodes on
// (5 results).
@compute @workgroup_size(64)
fn positionAfterSteps(@builtin(global_invocation_id) gid: vec3<u32>) {
    useAllBindings();
    let i = gid.x;
    if (i >= arrayLength(&results) / DIMENSIONS_COUNT) {
        return;
    }
    let start = (DIMENSIONS_COUNT + 1u) * i;
    let position = positionAfter(casePosition(start), cases[start + DIMENSIONS_COUNT]);
    storePosition(DIMENSIONS_COUNT * i, position);
}

// Results per node of `nodeRecords`: version, info words, position.
const NODE_RESULTS: u32 = 1u + NODE_INFO_WORDS + DIMENSIONS_COUNT;

// Case `i`: chunk-local node `i` → its version, info and position (`NODE_RESULTS` results).
@compute @workgroup_size(64)
fn nodeRecords(@builtin(global_invocation_id) gid: vec3<u32>) {
    useAllBindings();
    let i = gid.x;
    if (i >= params.nodeCount) {
        return;
    }
    let start = NODE_RESULTS * i;
    results[start] = getNodeVersion(i);
    let info = getNodeInfo(i);
    for (var k = 0u; k < NODE_INFO_WORDS; k++) {
        results[start + 1u + k] = info[k];
    }
    storePosition(start + 1u + NODE_INFO_WORDS, getNodePosition(i));
}

// Results per edge of `edgeRecords`: version, to, info, source node, from.
const EDGE_RESULTS: u32 = 1u + DIMENSIONS_COUNT + EDGE_INFO_WORDS + 1u + DIMENSIONS_COUNT;

// Case `i`: chunk-local edge `i` → its version, to, info, source node and from
// (`EDGE_RESULTS` results).
@compute @workgroup_size(64)
fn edgeRecords(@builtin(global_invocation_id) gid: vec3<u32>) {
    useAllBindings();
    let i = gid.x;
    if (i >= params.nodeCount * params.edgesPerNode) {
        return;
    }
    let start = EDGE_RESULTS * i;
    results[start] = getEdgeVersion(i);
    storePosition(start + 1u, getEdgeTo(i));
    let info = getEdgeInfo(i);
    for (var k = 0u; k < EDGE_INFO_WORDS; k++) {
        results[start + 1u + DIMENSIONS_COUNT + k] = info[k];
    }
    let nodeAt = start + 1u + DIMENSIONS_COUNT + EDGE_INFO_WORDS;
    results[nodeAt] = getEdgeNode(i);
    storePosition(nodeAt + 1u, getEdgeFrom(i));
}

// Case `i`: a position (5 words) → its chunk-local index or `NOT_IN_CHUNK` (1 result).
@compute @workgroup_size(64)
fn localNodeIndex(@builtin(global_invocation_id) gid: vec3<u32>) {
    useAllBindings();
    let i = gid.x;
    if (i >= arrayLength(&results)) {
        return;
    }
    results[i] = getLocalNodeIndex(casePosition(DIMENSIONS_COUNT * i));
}

// Word `k` of the info the `writeRecords` cases 6 and 7 write for `value`: every bit of a word
// is used, and the words differ. `info_word` in `src/engine/shader_tests` is the same.
fn infoWord(value: u32, k: u32) -> u32 {
    return value ^ (k * 0x9E3779B9u);
}

// One invocation applies every case `(operation, index, value)` in order: operation 0 sets byte
// `index` of `nodes`, 1 byte `index` of `edges`, 2 the version of node `index`, 3 the version
// of edge `index`, 4 the u32 at byte `index` of `nodes`, 5 that of `edges`, 6 the info of
// node `index` (to the words `infoWord` gives for `value`), 7 the info of edge `index`.
// The host checks the bytes of `nodes` and `edges` afterwards.
@compute @workgroup_size(1)
fn writeRecords() {
    useAllBindings();
    for (var c = 0u; c + 2u < arrayLength(&cases); c += 3u) {
        let index = cases[c + 1u];
        let value = cases[c + 2u];
        switch (cases[c]) {
            case 0u: {
                setNodesByte(index, value);
            }
            case 1u: {
                setEdgesByte(index, value);
            }
            case 2u: {
                setNodeVersion(index, value);
            }
            case 3u: {
                setEdgeVersion(index, value);
            }
            case 4u: {
                setNodesU32(index, value);
            }
            case 5u: {
                setEdgesU32(index, value);
            }
            case 6u: {
                var info: NodeInfo;
                for (var k = 0u; k < NODE_INFO_WORDS; k++) {
                    info[k] = infoWord(value, k);
                }
                setNodeInfo(index, info);
            }
            default: {
                var info: EdgeInfo;
                for (var k = 0u; k < EDGE_INFO_WORDS; k++) {
                    info[k] = infoWord(value, k);
                }
                setEdgeInfo(index, info);
            }
        }
    }
}

// Results per case of `nodeHelpers`: a byte, an i32, the info after a byte was set and after
// an i32 was.
const NODE_HELPER_RESULTS: u32 = 2u + 2u * NODE_INFO_WORDS;

// Case `at`, a byte of a node's info (`cases` holds the info's words, then the value to set):
// what `getNodeU8` and `getNodeI32` read there, then the info after `setNodeU8` wrote the
// value there, then after `setNodeI32` did. The i32 is left out (zeros) where it wouldn't fit.
@compute @workgroup_size(64)
fn nodeHelpers(@builtin(global_invocation_id) gid: vec3<u32>) {
    useAllBindings();
    let at = gid.x;
    if (at >= NODE_INFO_SIZE) {
        return;
    }
    var info: NodeInfo;
    for (var k = 0u; k < NODE_INFO_WORDS; k++) {
        info[k] = cases[k];
    }
    let value = cases[NODE_INFO_WORDS];
    let start = NODE_HELPER_RESULTS * at;
    results[start] = getNodeU8(info, at);
    var withByte = info;
    setNodeU8(&withByte, at, value);
    var withI32 = info;
    if (at + 4u <= NODE_INFO_SIZE) {
        results[start + 1u] = bitcast<u32>(getNodeI32(info, at));
        setNodeI32(&withI32, at, bitcast<i32>(value));
    }
    for (var k = 0u; k < NODE_INFO_WORDS; k++) {
        results[start + 2u + k] = withByte[k];
        results[start + 2u + NODE_INFO_WORDS + k] = withI32[k];
    }
}

// Results per case of `edgeHelpers`: a byte, an i16, the info after a byte was set and after
// an i16 was.
const EDGE_HELPER_RESULTS: u32 = 2u + 2u * EDGE_INFO_WORDS;

// Case `at`, a byte of an edge's info: as `nodeHelpers`, with `getEdgeU8`,
// `getEdgeI16`, `setEdgeU8` and `setEdgeI16`.
@compute @workgroup_size(64)
fn edgeHelpers(@builtin(global_invocation_id) gid: vec3<u32>) {
    useAllBindings();
    let at = gid.x;
    if (at >= EDGE_INFO_SIZE) {
        return;
    }
    var info: EdgeInfo;
    for (var k = 0u; k < EDGE_INFO_WORDS; k++) {
        info[k] = cases[k];
    }
    let value = cases[EDGE_INFO_WORDS];
    let start = EDGE_HELPER_RESULTS * at;
    results[start] = getEdgeU8(info, at);
    var withByte = info;
    setEdgeU8(&withByte, at, value);
    var withI16 = info;
    if (at + 2u <= EDGE_INFO_SIZE) {
        results[start + 1u] = bitcast<u32>(getEdgeI16(info, at));
        setEdgeI16(&withI16, at, bitcast<i32>(value));
    }
    for (var k = 0u; k < EDGE_INFO_WORDS; k++) {
        results[start + 2u + k] = withByte[k];
        results[start + 2u + EDGE_INFO_WORDS + k] = withI16[k];
    }
}

// Entries of a list `incomingLists` writes, and the words it writes for one record: the list's
// length, then the source and the index of each of its first `INCOMING_LIST_ENTRIES` entries.
const INCOMING_LIST_ENTRIES: u32 = 4u;
const INCOMING_RESULTS: u32 = 1u + INCOMING_LIST_ENTRIES * (DIMENSIONS_COUNT + 1u);

// Case `r`: record `params.firstNode + r` of the file, whose chunk's view `edgeTarget` holds
// → its list, walked as a model walks it from `NodeContext.firstIncoming` (`INCOMING_RESULTS`
// results). The walk stops after as many steps as the view has words, so a wrong link can't hang
// it.
@compute @workgroup_size(64)
fn incomingLists(@builtin(global_invocation_id) gid: vec3<u32>) {
    useAllBindings();
    let r = gid.x;
    if (r >= params.nodeCount) {
        return;
    }
    let start = INCOMING_RESULTS * r;
    var count = 0u;
    var at = getIncomingHead(params.firstNode + r);
    while (at != 0u && count < arrayLength(&edgeTarget)) {
        if (count < INCOMING_LIST_ENTRIES) {
            let entry = start + 1u + count * (DIMENSIONS_COUNT + 1u);
            storePosition(entry, incomingSource(at));
            results[entry + DIMENSIONS_COUNT] = incomingIndex(at);
        }
        count++;
        at = nextIncoming(at);
    }
    results[start] = count;
}
