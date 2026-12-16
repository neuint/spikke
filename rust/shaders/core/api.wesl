// What a model is written with: the byte helpers for info, and deterministic random numbers.
//
// A model is one module, `model.wesl`, that declares:
//
//   const CHANNELS: u32 = 1u;                  // inbox values per neuron, 1 to 16
//   fn initNeuron(context: NeuronContext) -> NeuronInfo
//   fn initSynapse(context: SynapseContext) -> SynapseInit
//   fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult
//   fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult
//
// `initNeuron` and `initSynapse` run once, when the network is created. In every tick `neuron`
// runs for every neuron, with what it was sent in the tick before; then `synapse` runs for every
// synapse of every neuron, whatever its output: `neuron` is the neuron's new info and `output`
// its output in this tick, and `info` and `context` are the synapse as it was when the tick
// began. It returns what the synapse sends now, and its info and destination from the next tick
// on. The four functions must be pure: the same arguments give the same result, on every
// machine. Use integers; floats differ between GPUs.
//
// A model may also edit any synapse of the network, by declaring:
//
//   const CHANGES: u32 = 2u;                   // edits a neuron may ask for in a tick, 1 to 16
//   fn change(info: NeuronInfo, output: u32, context: NeuronContext, k: u32) -> SynapseChange
//
// See `changing.wesl` for when it runs and `SynapseChange` in `structs.wesl` for what it does.
// And it may add a synapse of each neuron's own in every tick, by declaring:
//
//   fn connect(info: NeuronInfo, output: u32, context: NeuronContext) -> Connection
//
// See `connecting.wesl` for when it runs and `Connection` in `structs.wesl` for what it does.
//
// `neuron` and `change` may read which synapses lead to their neuron (`NeuronContext`): start
// at `context.firstIncoming`, read `incomingSource(at)` and `incomingIndex(at)`, then
// `at = nextIncoming(at)`, until `at` is 0. The bytes of the entries are those of the view of
// the chunk's lists, which differ by tier and chunk size, and hold for one tick only: a barrier
// may compact the lists and move every entry. So a list position is a cursor that holds only
// within the tick and for the neuron that read it: keep it in no info or output, and do no
// arithmetic on it other than passing it to the helpers below, or a run's bytes differ by tier.

import package::core::constants::{COORDINATE_SIZE, DIMENSIONS_COUNT, INCOMING_INDEX_SIZE};
import package::core::structs::{NeuronInfo, Position, SynapseInfo};
import package::core::bindings::{dimensions, params};
import package::core::navigate::{getSynapseToSize, getTargetsU16, getTargetsU32};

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

// A neuron's info is four words and a synapse's two, four bytes to a word (`NeuronInfo` and
// `SynapseInfo` in `structs.wesl`): use a word as it is (`info[1]` is the u32 in bytes 4..8), or
// read and write single bytes and integers at any byte with the functions below.

// Little-endian i32 in bytes `at..at + 4` of a neuron's info; it may straddle two words.
fn getNeuronI32(info: NeuronInfo, at: u32) -> i32 {
    var words = info;
    let shift = (at % 4u) * 8u;
    if (shift == 0u) {
        return bitcast<i32>(words[at / 4u]);
    }
    return bitcast<i32>((words[at / 4u] >> shift) | (words[at / 4u + 1u] << (32u - shift)));
}

// Writes `value` as a little-endian i32 into bytes `at..at + 4` of a neuron's info.
fn setNeuronI32(info: ptr<function, NeuronInfo>, at: u32, value: i32) {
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

// Byte `at` of a neuron's info.
fn getNeuronU8(info: NeuronInfo, at: u32) -> u32 {
    var words = info;
    return (words[at / 4u] >> ((at % 4u) * 8u)) & 0xFFu;
}

// Sets byte `at` of a neuron's info to the low 8 bits of `value`.
fn setNeuronU8(info: ptr<function, NeuronInfo>, at: u32, value: u32) {
    let shift = (at % 4u) * 8u;
    (*info)[at / 4u] = ((*info)[at / 4u] & ~(0xFFu << shift)) | ((value & 0xFFu) << shift);
}

// Little-endian i16 in bytes `at..at + 2` of a synapse's info.
fn getSynapseI16(info: SynapseInfo, at: u32) -> i32 {
    let bits = getSynapseU8(info, at) | (getSynapseU8(info, at + 1u) << 8u);
    // Sign-extends the 16 bits.
    return bitcast<i32>(bits << 16u) >> 16u;
}

// Writes `value` as a little-endian i16 into bytes `at..at + 2` of a synapse's info.
fn setSynapseI16(info: ptr<function, SynapseInfo>, at: u32, value: i32) {
    let bits = bitcast<u32>(value);
    setSynapseU8(info, at, bits);
    setSynapseU8(info, at + 1u, bits >> 8u);
}

// Byte `at` of a synapse's info.
fn getSynapseU8(info: SynapseInfo, at: u32) -> u32 {
    var words = info;
    return (words[at / 4u] >> ((at % 4u) * 8u)) & 0xFFu;
}

// Sets byte `at` of a synapse's info to the low 8 bits of `value`.
fn setSynapseU8(info: ptr<function, SynapseInfo>, at: u32, value: u32) {
    let shift = (at % 4u) * 8u;
    (*info)[at / 4u] = ((*info)[at / 4u] & ~(0xFFu << shift)) | ((value & 0xFFu) << shift);
}

// The list of the synapses that lead to a neuron, as the tick began: `at` is the byte of one of
// its entries, from `NeuronContext.firstIncoming` or `nextIncoming`. A cursor for this tick and
// this neuron only, whose value differs by tier and chunk: keep it in no info or output, and do
// nothing with it but pass it to `nextIncoming`, `incomingSource` and `incomingIndex`.

// The byte of the entry after the one at `at` in its list; 0 at the end of the list.
fn nextIncoming(at: u32) -> u32 {
    // The low word of the link: a view fits one binding, less than 4 GiB.
    return getTargetsU32(at + getSynapseToSize() + INCOMING_INDEX_SIZE);
}

// The neuron the synapse of the entry at `at` comes from.
fn incomingSource(at: u32) -> Position {
    var position: Position;
    for (var d = 0u; d < params.dimensionCount; d++) {
        position[d] = getTargetsU16(at + d * COORDINATE_SIZE);
    }
    return position;
}

// Which of its source's synapses the entry at `at` is, from 0; `NO_INDEX` (`constants.wesl`)
// for one added by `connect`.
fn incomingIndex(at: u32) -> u32 {
    return getTargetsU32(at + getSynapseToSize());
}
