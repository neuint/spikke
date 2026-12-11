// Test entry points for the helpers in `navigate.wesl`, driven by `src/shader_tests.rs`. Each
// invocation `i` runs case `i`: it reads its input from `cases` and writes its output to
// `results`, which the host compares with its own computation.

import package::constants::{COORDINATE_SIZE, DIMENSIONS_COUNT, NEURON_INFO_SIZE, NEURON_SIZE, NEURON_VERSION_SIZE, NEURONS_PER_INVOCATION, SYNAPSE_INFO_SIZE, SYNAPSE_VERSION_SIZE};
import package::structs::Position;
import package::bindings::{dimensions, edges, firstPosition, nodes, params};
import package::navigate::{getEdgesByte, getEdgesU16, getLocalNeuronIndex, getNeuronIndex, getNeuronInfo, getNeuronPosition, getNeuronVersion, getNodesByte, getNodesU16, getSynapseFrom, getSynapseInfo, getSynapseNeuron, getSynapseSize, getSynapseTo, getSynapseToSize, getSynapseVersion, positionAfter, setEdgesByte, setNeuronVersion, setNodesByte, setSynapseVersion};

@group(0) @binding(5) var<storage, read> cases: array<u32>;
@group(0) @binding(6) var<storage, read_write> results: array<u32>;

// Uses every binding, so all entry points share one layout and the host can bind buffers 0..=6
// to each of them.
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
}

// Case `i`: byte `i` and the u16 at byte `i` of both `nodes` and `edges` (4 results).
@compute @workgroup_size(64)
fn readBytes(@builtin(global_invocation_id) gid: vec3<u32>) {
    useAllBindings();
    let i = gid.x;
    if (i >= arrayLength(&results) / 4u) {
        return;
    }
    results[4u * i] = getNodesByte(i);
    results[4u * i + 1u] = getEdgesByte(i);
    results[4u * i + 2u] = getNodesU16(i);
    results[4u * i + 3u] = getEdgesU16(i);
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

// Results per neuron of `neuronRecords`: version, info bytes, position.
const NEURON_RESULTS: u32 = 1u + NEURON_INFO_SIZE + DIMENSIONS_COUNT;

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
    for (var k = 0u; k < NEURON_INFO_SIZE; k++) {
        results[start + 1u + k] = info[k];
    }
    storePosition(start + 1u + NEURON_INFO_SIZE, getNeuronPosition(i));
}

// Results per synapse of `synapseRecords`: version, to, info, source neuron, from.
const SYNAPSE_RESULTS: u32 = 1u + DIMENSIONS_COUNT + SYNAPSE_INFO_SIZE + 1u + DIMENSIONS_COUNT;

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
    for (var k = 0u; k < SYNAPSE_INFO_SIZE; k++) {
        results[start + 1u + DIMENSIONS_COUNT + k] = info[k];
    }
    let neuronAt = start + 1u + DIMENSIONS_COUNT + SYNAPSE_INFO_SIZE;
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

// One invocation applies every case `(operation, index, value)` in order: operation 0 sets byte
// `index` of `nodes`, 1 byte `index` of `edges`, 2 the version of neuron `index`, 3 the version
// of synapse `index`. The host checks the bytes of `nodes` and `edges` afterwards.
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
            default: {
                setSynapseVersion(index, value);
            }
        }
    }
}
