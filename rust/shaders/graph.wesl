// The compute shader the host runs over each chunk of consecutive neurons (see `navigate.wesl`
// for the record layout and the space they live in, `api.wesl` for what a model is).
//
// `create` fills a new network: it asks the model for every neuron's info and for every
// synapse's target and info. `tick` advances the chunk's neurons by one tick: each reads what it
// was sent in the tick before (`inbox`), the model's `neuron` gives its new info and its output,
// and for an output that isn't 0 the model's `synapse` says what each of its synapses adds to
// the inbox of the neuron it leads to (`nextInbox`, which the neurons read in the next tick).
// Both entry points count: `create` leaves version 0, `tick` adds 1 to the neuron's version.
//
// A model with a `learn` function also changes its synapses: in every tick, for every synapse,
// `learn` gives the synapse's new info bytes, and its version goes up by one like its neuron's.
// A synapse sends with the info it had before the tick; what it learned counts from the next.
//
// A file can be one shard of a network. What a synapse sends to a neuron of another shard goes
// to `outbox`; the host passes it on, and that shard's `deliver` adds it to its `nextInbox`
// before the tick ends, so it is read in the next tick like any other signal.
//
// `tick` also adds every neuron's new record to `digest`, and `seal`, run once after every chunk
// of a tick, adds what the file's own synapses sent: sums that are the same on every machine
// that ran the tick, whatever its chunks, so replicas of a shard can compare results.

import package::constants::{DIGEST_BLOCK_SIZE, DIGEST_WORDS, DIMENSIONS_COUNT, INCOMING_RECORD_SIZE, NEURONS_PER_INVOCATION, NEURON_INFO_SIZE, OUTBOX_RECORD_SIZE};
import package::structs::{NeuronContext, Position, SynapseContext};
import package::bindings::{digest, dimensions, incoming, inbox, nextInbox, outbox, outputs, params};
import package::navigate::{NOT_IN_SHARD, getNeuronInfo, getNeuronPosition, getNeuronVersion, getShardNeuronIndex, getSynapseIndex, getSynapseInfo, getSynapseTo, getSynapseVersion, setNeuronInfo, setNeuronVersion, setSynapseInfo, setSynapseTo, setSynapseVersion};
import package::api::mix;
import package::model::{CHANNELS, initNeuron, initSynapse, neuron, synapse};
import package::learning::{LEARNS, learn};

override WORKGROUP_SIZE: u32 = 256u;

// The seed of the neuron at `position`: its own number in this network, wherever the neuron's
// chunk or shard starts.
fn neuronSeed(position: Position) -> u32 {
    var coordinates = position;
    var seed = mix(params.networkLow, params.networkHigh);
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        seed = mix(seed, coordinates[d]);
    }
    return seed;
}

// The seed of synapse `i` of the neuron whose seed is `seed`.
fn synapseSeed(seed: u32, i: u32) -> u32 {
    return mix(seed ^ 0xA511E9B3u, i);
}

// Number of digest blocks the file's neurons fill.
fn digestBlocks() -> u32 {
    return (params.shardNodes + DIGEST_BLOCK_SIZE - 1u) / DIGEST_BLOCK_SIZE;
}

// Adds the hash `h` of one neuron's state to block `block` of `digest`. A sum of hashes: the
// same in any order, and a changed neuron changes it.
fn addToDigest(block: u32, h: u32) {
    for (var j = 0u; j < DIGEST_WORDS; j++) {
        atomicAdd(&digest[block * DIGEST_WORDS + j], mix(h, j + 1u));
    }
}

// One invocation per `NEURONS_PER_INVOCATION` consecutive neurons of the chunk, so that each
// invocation owns the whole words its neuron records cover, and the synapses of its neurons.
@compute @workgroup_size(WORKGROUP_SIZE)
fn create(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    // Large dispatches are spread over a 2D grid (see `Gpu::dispatch`).
    let invocation = gid.x + gid.y * groups.x * WORKGROUP_SIZE;
    let invocations = (params.nodeCount + NEURONS_PER_INVOCATION - 1u) / NEURONS_PER_INVOCATION;
    if (invocation >= invocations) {
        return;
    }

    let first = invocation * NEURONS_PER_INVOCATION;
    let end = min(first + NEURONS_PER_INVOCATION, params.nodeCount);
    var nowhere: Position;
    for (var n = first; n < end; n++) {
        let position = getNeuronPosition(n);
        let seed = neuronSeed(position);
        setNeuronVersion(n, 0u);
        setNeuronInfo(n, initNeuron(NeuronContext(position, seed, 0u)));
        for (var i = 0u; i < params.edgesPerNode; i++) {
            let s = getSynapseIndex(n, i);
            let made = initSynapse(SynapseContext(position, nowhere, i, synapseSeed(seed, i), 0u));
            // A target outside the space is brought back into it.
            var destination = made.destination;
            for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
                destination[d] = destination[d] % dimensions[d];
            }
            setSynapseVersion(s, 0u);
            setSynapseTo(s, destination);
            setSynapseInfo(s, made.info);
        }
    }
}

// One invocation per `NEURONS_PER_INVOCATION` consecutive neurons, as in `create`. Synapses are
// only read, unless the model learns: then each invocation writes the synapses of its own
// neurons, which are whole words (see `NEURONS_PER_INVOCATION`). What synapses send is added
// atomically, and integer addition gives the same sum in any order.
@compute @workgroup_size(WORKGROUP_SIZE)
fn tick(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    let invocation = gid.x + gid.y * groups.x * WORKGROUP_SIZE;
    let invocations = (params.nodeCount + NEURONS_PER_INVOCATION - 1u) / NEURONS_PER_INVOCATION;
    if (invocation >= invocations) {
        return;
    }

    let first = invocation * NEURONS_PER_INVOCATION;
    let end = min(first + NEURONS_PER_INVOCATION, params.nodeCount);
    for (var n = first; n < end; n++) {
        let position = getNeuronPosition(n);
        let seed = neuronSeed(position);
        var received: array<i32, CHANNELS>;
        let at = (params.firstNode + n) * CHANNELS;
        for (var c = 0u; c < CHANNELS; c++) {
            received[c] = inbox[at + c];
        }
        let result = neuron(getNeuronInfo(n), received, NeuronContext(position, seed, params.tick));
        let version = (getNeuronVersion(n) + 1u) & 0xFFu;
        setNeuronVersion(n, version);
        setNeuronInfo(n, result.info);
        // The neuron's index in the file, its version and its info bytes, four to a word.
        var written = result.info;
        var h = mix(mix(0x6E6F6465u, params.firstNode + n), version);
        for (var k = 0u; k < NEURON_INFO_SIZE; k += 4u) {
            h = mix(h, written[k] | (written[k + 1u] << 8u) | (written[k + 2u] << 16u) | (written[k + 3u] << 24u));
        }
        addToDigest((params.firstNode + n) / DIGEST_BLOCK_SIZE, h);
        // A whole word per neuron, so invocations don't share one.
        outputs[n] = result.output;
        if (result.output == 0u && !LEARNS) {
            continue;
        }
        // What the tick made of the neuron's synapses, for a model that learns.
        var e = mix(0x65646765u, params.firstNode + n);
        for (var i = 0u; i < params.edgesPerNode; i++) {
            let s = getSynapseIndex(n, i);
            let destination = getSynapseTo(s);
            let context = SynapseContext(position, destination, i, synapseSeed(seed, i), params.tick);
            let synapseInfo = getSynapseInfo(s);
            if (LEARNS) {
                let learned = learn(synapseInfo, result.info, result.output, context);
                let synapseVersion = (getSynapseVersion(s) + 1u) & 0xFFu;
                setSynapseVersion(s, synapseVersion);
                setSynapseInfo(s, learned);
                // Where the synapse leads, then its version and its info bytes.
                var kept = learned;
                var to = destination;
                e = mix(e, to[0] | (to[1] << 16u));
                e = mix(e, to[2] | (to[3] << 16u));
                e = mix(e, to[4]);
                e = mix(e, synapseVersion | ((kept[0] & 0xFFu) << 8u) | ((kept[1] & 0xFFu) << 16u) | ((kept[2] & 0xFFu) << 24u));
                e = mix(e, (kept[3] & 0xFFu) | ((kept[4] & 0xFFu) << 8u));
                if (i + 1u == params.edgesPerNode) {
                    addToDigest(2u * digestBlocks() + (params.firstNode + n) / DIGEST_BLOCK_SIZE, e);
                }
            }
            if (result.output == 0u) {
                continue;
            }
            let signal = synapse(synapseInfo, result.output, context);
            if (signal.amount == 0 || signal.channel >= CHANNELS) {
                continue;
            }
            let receiver = getShardNeuronIndex(destination);
            if (receiver != NOT_IN_SHARD && receiver < params.shardNodes) {
                atomicAdd(&nextInbox[receiver * CHANNELS + signal.channel], signal.amount);
                continue;
            }
            // A neuron of another shard. The outbox has room for every synapse of the chunk, so
            // the guard only holds off a host that sized it wrongly.
            let record = atomicAdd(&outbox[0], 1u);
            if (record < params.outboxCapacity) {
                var to = destination;
                let at = 1u + record * OUTBOX_RECORD_SIZE;
                atomicStore(&outbox[at], to[0] | (to[1] << 16u));
                atomicStore(&outbox[at + 1u], to[2] | (to[3] << 16u));
                atomicStore(&outbox[at + 2u], to[4]);
                atomicStore(&outbox[at + 3u], signal.channel);
                atomicStore(&outbox[at + 4u], bitcast<u32>(signal.amount));
            }
        }
    }
}

// Adds the signals other shards sent in this tick to the inboxes: one invocation per record of
// `incoming`. The host leaves out records for neurons or channels this file doesn't have.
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

// Adds what the file's own synapses sent in this tick to `digest`: one invocation per neuron of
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
