import package::constants::{NEURON_SIZE, NEURON_VERSION_SIZE, COORDINATE_SIZE, DIMENTIONS_COUNT};
import package::structs::Params;

const WORD_SIZE = 32u;

@group(0) @binding(0) var<storage, read_write> dimentions: array<u32>;
@group(0) @binding(0) var<storage, read_write> position: array<u32>;
@group(0) @binding(0) var<storage, read_write> nodes: array<u32>;
@group(0) @binding(1) var<storage, read_write> edges: array<u32>;
@group(0) @binding(2) var<uniform> params: Params;

fn getByte(index: u32, isNodes: bool, leftShift: u32) -> u32 {
    var word;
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
    return getByte(index, true, 0);
}

fn getEdgesByteLeftShift(index: u32, leftShift: u32) -> u32 {
    return getByte(index, false, leftShift);
}

fn getEdgesByte(index: u32) -> u32 {
    return getByte(index, false, 0);
}

fn getNeuronByteIndex(position: array<u32, 5>) -> u32 {
    var result: u32;
    var multiplication = 1u;
    for (var i: u32 = 0; i < DIMENTIONS_COUNT; i++) {
        result += position[i] * NEURON_SIZE * multiplication;
        multiplication *= dimentions[i];
    }
    return result;
}

fn getNeuronVersion(position: array<u32, 5>) -> u32 {
    return getNodesByte(getNeuronByteIndex(position) * NEURON_SIZE);
}

fn getNeuronSynapseVersion(n: u32, i: u32) -> u32 {
    return getNodesByte(n * NEURON_SIZE);
}

fn getNeuronInfo(n: u32) -> array<u32, 4> {
    let positionIndex = n * NEURON_SIZE + NEURON_VERSION_SIZE;
    return array<u32, 4>(
        getNodesByte(positionIndex),
        getNodesByte(positionIndex + 1),
        getNodesByte(positionIndex + 2),
        getNodesByte(positionIndex + 3)
    );
}
