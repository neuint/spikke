// Test entry points for the helpers in `navigate.wesl` and the info helpers of `api.wesl`,
// driven by `src/engine/shader_tests`. Each
// invocation `i` runs case `i`: it reads its input from `cases` and writes its output to
// `results`, which the host compares with its own computation.

import package::core::constants::{COORDINATE_SIZE, DIMENSIONS_COUNT, NEURON_INFO_SIZE, NEURON_INFO_WORDS, NEURON_SIZE, NEURON_VERSION_SIZE, NEURONS_PER_INVOCATION, NO_INDEX, SYNAPSE_INFO_SIZE, SYNAPSE_INFO_WORDS, SYNAPSE_VERSION_SIZE};
import package::core::structs::{NeuronInfo, Position, SynapseInfo};
import package::core::api::{getNeuronI32, getNeuronU8, getSynapseI16, getSynapseU8, incomingIndex, incomingSource, nextIncoming, setNeuronI32, setNeuronU8, setSynapseI16, setSynapseU8};
import package::core::bindings::{dimensions, edges, firstPosition, nodes, params, synapseTarget};
import package::core::navigate::{getEdgesByte, getEdgesU16, getEdgesU32, getIncomingHead, getLocalNeuronIndex, getNeuronIndex, getNeuronInfo, getNeuronPosition, getNeuronVersion, getNodesByte, getNodesU16, getNodesU32, getSynapseFrom, getSynapseInfo, getSynapseNeuron, getSynapseSize, getSynapseTo, getSynapseToSize, getSynapseVersion, positionAfter, setEdgesByte, setEdgesU32, setNeuronInfo, setNeuronVersion, setNodesByte, setNodesU32, setSynapseInfo, setSynapseVersion};

@group(0) @binding(5) var<storage, read> cases: array<u32>;
@group(0) @binding(6) var<storage, read_write> results: array<u32>;

// Uses every binding but `synapseTarget`, so all entry points share one layout and the host can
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
    results[2] = NEURON_VERSION_SIZE;
    results[3] = NEURON_INFO_SIZE;
    results[4] = NEURON_SIZE;
    results[5] = SYNAPSE_VERSION_SIZE;
    results[6] = SYNAPSE_INFO_SIZE;
    results[7] = NEURONS_PER_INVOCATION;
    // These two follow from `params.dimensionCount`.
    results[8] = getSynapseToSize();
    results[9] = getSynapseSize();
    results[10] = NEURON_INFO_WORDS;
    results[11] = SYNAPSE_INFO_WORDS;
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

// Case `i`: a position (5 words) → its neuron index (1 result).
@compute @workgroup_size(64)
fn neuronIndex(@builtin(global_invocation_id) gid: vec3<u32>) {
    useAllBindings();
    let i = gid.x;
    if (i >= arrayLength(&results)) {
        return;
    }
    results[i] = getNeuronIndex(casePosition(DIMENSIONS_COUNT * i));
}

// Case `i`: a start position and a step count (6 words) → the position that many neurons on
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

// Results per neuron of `neuronRecords`: version, info words, position.
const NEURON_RESULTS: u32 = 1u + NEURON_INFO_WORDS + DIMENSIONS_COUNT;

// Case `i`: chunk-local neuron `i` → its version, info and position (`NEURON_RESULTS` results).
@compute @workgroup_size(64)
fn neuronRecords(@builtin(global_invocation_id) gid: vec3<u32>) {
    useAllBindings();
    let i = gid.x;
    if (i >= params.nodeCount) {
        return;
    }
    let start = NEURON_RESULTS * i;
    results[start] = getNeuronVersion(i);
    let info = getNeuronInfo(i);
    for (var k = 0u; k < NEURON_INFO_WORDS; k++) {
        results[start + 1u + k] = info[k];
    }
    storePosition(start + 1u + NEURON_INFO_WORDS, getNeuronPosition(i));
}

// Results per synapse of `synapseRecords`: version, to, info, source neuron, from.
const SYNAPSE_RESULTS: u32 = 1u + DIMENSIONS_COUNT + SYNAPSE_INFO_WORDS + 1u + DIMENSIONS_COUNT;

// Case `i`: chunk-local synapse `i` → its version, to, info, source neuron and from
// (`SYNAPSE_RESULTS` results).
@compute @workgroup_size(64)
fn synapseRecords(@builtin(global_invocation_id) gid: vec3<u32>) {
    useAllBindings();
    let i = gid.x;
    if (i >= params.nodeCount * params.edgesPerNode) {
        return;
    }
    let start = SYNAPSE_RESULTS * i;
    results[start] = getSynapseVersion(i);
    storePosition(start + 1u, getSynapseTo(i));
    let info = getSynapseInfo(i);
    for (var k = 0u; k < SYNAPSE_INFO_WORDS; k++) {
        results[start + 1u + DIMENSIONS_COUNT + k] = info[k];
    }
    let neuronAt = start + 1u + DIMENSIONS_COUNT + SYNAPSE_INFO_WORDS;
    results[neuronAt] = getSynapseNeuron(i);
    storePosition(neuronAt + 1u, getSynapseFrom(i));
}

// Case `i`: a position (5 words) → its chunk-local index or `NOT_IN_CHUNK` (1 result).
@compute @workgroup_size(64)
fn localNeuronIndex(@builtin(global_invocation_id) gid: vec3<u32>) {
    useAllBindings();
    let i = gid.x;
    if (i >= arrayLength(&results)) {
        return;
    }
    results[i] = getLocalNeuronIndex(casePosition(DIMENSIONS_COUNT * i));
}

// Word `k` of the info the `writeRecords` cases 6 and 7 write for `value`: every bit of a word
// is used, and the words differ. `info_word` in `src/engine/shader_tests` is the same.
fn infoWord(value: u32, k: u32) -> u32 {
    return value ^ (k * 0x9E3779B9u);
}

// One invocation applies every case `(operation, index, value)` in order: operation 0 sets byte
// `index` of `nodes`, 1 byte `index` of `edges`, 2 the version of neuron `index`, 3 the version
// of synapse `index`, 4 the u32 at byte `index` of `nodes`, 5 that of `edges`, 6 the info of
// neuron `index` (to the words `infoWord` gives for `value`), 7 the info of synapse `index`.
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
                setNeuronVersion(index, value);
            }
            case 3u: {
                setSynapseVersion(index, value);
            }
            case 4u: {
                setNodesU32(index, value);
            }
            case 5u: {
                setEdgesU32(index, value);
            }
            case 6u: {
                var info: NeuronInfo;
                for (var k = 0u; k < NEURON_INFO_WORDS; k++) {
                    info[k] = infoWord(value, k);
                }
                setNeuronInfo(index, info);
            }
            default: {
                var info: SynapseInfo;
                for (var k = 0u; k < SYNAPSE_INFO_WORDS; k++) {
                    info[k] = infoWord(value, k);
                }
                setSynapseInfo(index, info);
            }
        }
    }
}

// Results per case of `neuronHelpers`: a byte, an i32, the info after a byte was set and after
// an i32 was.
const NEURON_HELPER_RESULTS: u32 = 2u + 2u * NEURON_INFO_WORDS;

// Case `at`, a byte of a neuron's info (`cases` holds the info's words, then the value to set):
// what `getNeuronU8` and `getNeuronI32` read there, then the info after `setNeuronU8` wrote the
// value there, then after `setNeuronI32` did. The i32 is left out (zeros) where it wouldn't fit.
@compute @workgroup_size(64)
fn neuronHelpers(@builtin(global_invocation_id) gid: vec3<u32>) {
    useAllBindings();
    let at = gid.x;
    if (at >= NEURON_INFO_SIZE) {
        return;
    }
    var info: NeuronInfo;
    for (var k = 0u; k < NEURON_INFO_WORDS; k++) {
        info[k] = cases[k];
    }
    let value = cases[NEURON_INFO_WORDS];
    let start = NEURON_HELPER_RESULTS * at;
    results[start] = getNeuronU8(info, at);
    var withByte = info;
    setNeuronU8(&withByte, at, value);
    var withI32 = info;
    if (at + 4u <= NEURON_INFO_SIZE) {
        results[start + 1u] = bitcast<u32>(getNeuronI32(info, at));
        setNeuronI32(&withI32, at, bitcast<i32>(value));
    }
    for (var k = 0u; k < NEURON_INFO_WORDS; k++) {
        results[start + 2u + k] = withByte[k];
        results[start + 2u + NEURON_INFO_WORDS + k] = withI32[k];
    }
}

// Results per case of `synapseHelpers`: a byte, an i16, the info after a byte was set and after
// an i16 was.
const SYNAPSE_HELPER_RESULTS: u32 = 2u + 2u * SYNAPSE_INFO_WORDS;

// Case `at`, a byte of a synapse's info: as `neuronHelpers`, with `getSynapseU8`,
// `getSynapseI16`, `setSynapseU8` and `setSynapseI16`.
@compute @workgroup_size(64)
fn synapseHelpers(@builtin(global_invocation_id) gid: vec3<u32>) {
    useAllBindings();
    let at = gid.x;
    if (at >= SYNAPSE_INFO_SIZE) {
        return;
    }
    var info: SynapseInfo;
    for (var k = 0u; k < SYNAPSE_INFO_WORDS; k++) {
        info[k] = cases[k];
    }
    let value = cases[SYNAPSE_INFO_WORDS];
    let start = SYNAPSE_HELPER_RESULTS * at;
    results[start] = getSynapseU8(info, at);
    var withByte = info;
    setSynapseU8(&withByte, at, value);
    var withI16 = info;
    if (at + 2u <= SYNAPSE_INFO_SIZE) {
        results[start + 1u] = bitcast<u32>(getSynapseI16(info, at));
        setSynapseI16(&withI16, at, bitcast<i32>(value));
    }
    for (var k = 0u; k < SYNAPSE_INFO_WORDS; k++) {
        results[start + 2u + k] = withByte[k];
        results[start + 2u + SYNAPSE_INFO_WORDS + k] = withI16[k];
    }
}

// Entries of a list `incomingLists` writes, and the words it writes for one record: the list's
// length, then the source and the index of each of its first `INCOMING_LIST_ENTRIES` entries.
const INCOMING_LIST_ENTRIES: u32 = 4u;
const INCOMING_RESULTS: u32 = 1u + INCOMING_LIST_ENTRIES * (DIMENSIONS_COUNT + 1u);

// Case `r`: record `params.firstNode + r` of the file, whose chunk's view `synapseTarget` holds
// → its list, walked as a model walks it from `NeuronContext.firstIncoming` (`INCOMING_RESULTS`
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
    while (at != 0u && count < arrayLength(&synapseTarget)) {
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
