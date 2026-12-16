import package::core::constants::{DIMENSIONS_COUNT, NEURON_INFO_WORDS, SYNAPSE_INFO_WORDS};

// Per-chunk scalars; field for field `Params` in `src/engine/chunk_processor`.
struct Params {
    // Neurons in the chunk.
    nodeCount: u32,
    // Synapses per neuron.
    edgesPerNode: u32,
    // Dimensions the space uses, `DIMENSIONS_COUNT`: a synapse stores a coordinate for each.
    dimensionCount: u32,
    // Index within the file (the shard) of the chunk's first neuron.
    firstNode: u32,
    // Neurons in the file: the inboxes hold `CHANNELS` values for each.
    shardNodes: u32,
    // The tick being run, counted from 0 since the network was created (its low 32 bits).
    tick: u32,
    // The network's id, which seeds `random`: low and high half.
    networkLow: u32,
    networkHigh: u32,
    // Signals the outbox has room for; 0 when the file is the whole network and needs none.
    outboxCapacity: u32,
    // Records of `incoming` that `deliver` adds to the inboxes.
    incomingCount: u32,
    // The entries of `changed` that one `gather` dispatch copies: from `changedFirst` on,
    // `changedCount` of them (no more than `packed` holds).
    changedFirst: u32,
    changedCount: u32,
    // Edits the edit outbox has room for: `CHANGES` for each neuron of the chunk.
    editCapacity: u32,
    // Synapses the connect outbox has room for: one for each neuron of the chunk, 0 for a model
    // without `connect`.
    connectCapacity: u32,
}

// A point of the space: one coordinate per dimension, dimension 0 first.
alias Position = array<u32, DIMENSIONS_COUNT>;

// A neuron's 16 info bytes as four words: byte `b` is bits `8 * (b % 4)` on of word `b / 4`
// (little-endian, as in the file), so word `k` is the u32 in bytes `4k..4k + 4`.
alias NeuronInfo = array<u32, NEURON_INFO_WORDS>;

// A synapse's 5 info bytes as two words, laid out like `NeuronInfo`: word 0 is bytes 0..4, and
// the low 8 bits of word 1 are byte 4. The rest of word 1 isn't kept: it reads as 0.
alias SynapseInfo = array<u32, SYNAPSE_INFO_WORDS>;

// What `neuron` and `initNeuron` are told about the neuron they are called for.
struct NeuronContext {
    // Where the neuron is in the space.
    position: Position,
    // A number of this neuron's own, the same in every tick and on every machine: pass it to
    // `random`.
    seed: u32,
    // The tick being run, counted from 0; 0 in `initNeuron`.
    tick: u32,
    // The neuron's version byte: which kind of neuron it is. Only a set-up file writes it
    // (see `setup.wesl`), so it is 0 in `initNeuron` and in a file created without one.
    version: u32,
    // The byte of the first entry of the list of the synapses that lead to this neuron, 0 when
    // none does; always 0 in `initNeuron`. Walk it with `incomingSource`, `incomingIndex` and
    // `nextIncoming` of `api.wesl`. The list is as it was when the tick began. The byte is one
    // of the view of the chunk's lists the GPU holds, and holds for this tick only: a barrier
    // may compact the lists and move their entries, and another chunk, tier or chunk size has
    // another view. It is a cursor for this tick and this neuron only: keep it in no info or
    // output, and do no arithmetic on it other than passing it to the helpers.
    firstIncoming: u32,
}

// What `neuron` returns.
struct NeuronResult {
    // The neuron's info bytes after this tick.
    info: NeuronInfo,
    // What the neuron sends along its synapses in this tick; 0 sends nothing.
    output: u32,
}

// What `synapse` and `initSynapse` are told about the synapse they are called for, as it was
// when the tick began.
struct SynapseContext {
    // The neuron the synapse comes from.
    source: Position,
    // The neuron it leads to; all zero in `initSynapse`, which chooses it.
    destination: Position,
    // Which of its neuron's synapses it is, from 0.
    index: u32,
    // A number of this synapse's own, like `NeuronContext.seed`.
    seed: u32,
    // The tick being run, counted from 0; 0 in `initSynapse`.
    tick: u32,
    // The synapse's version byte: which kind of synapse it is. Only a set-up file writes it, so
    // it is 0 in `initSynapse` and in a file created without one.
    version: u32,
    // The version byte of the neuron the synapse comes from.
    neuronVersion: u32,
}

// What a synapse sends in a tick: `amount` is added to inbox value `channel` of the neuron the
// synapse led to when the tick began, where the neuron finds it in the next tick. An amount of
// 0, or a channel the model doesn't have, sends nothing.
struct Signal {
    channel: u32,
    amount: i32,
}

// What `synapse` returns: what the synapse sends in this tick, and its info bytes and the neuron
// it leads to from the next tick on. A destination outside the space is brought back into it,
// as in `initSynapse`.
struct SynapseResult {
    signal: Signal,
    info: SynapseInfo,
    destination: Position,
}

// What `change` returns: an edit of any synapse of the network, the `k`th a neuron asks for in a
// tick. The host applies the edits of a tick once every neuron has run it, after what `synapse`
// made of the synapses, sorted by synapse (its source's index in the space, then its index) and
// then by the neuron that asked (its index, then `k`): each sets only what it marks, and a later
// one wins. They are read from the next tick on. An edit of a synapse that doesn't exist (an
// index past the synapses per neuron, or a source outside the space) is dropped and counted.
struct SynapseChange {
    // Whether the neuron asks for this edit at all; nothing else counts without it.
    wanted: bool,
    // The neuron the synapse belongs to.
    source: Position,
    // Which of its synapses, from 0.
    index: u32,
    // Whether to set the synapse's info bytes, and what to.
    setInfo: bool,
    info: SynapseInfo,
    // Whether to set the neuron the synapse leads to, and which. A destination outside the space
    // is brought back into it, as in `initSynapse`.
    setDestination: bool,
    destination: Position,
}

// What `connect` returns: a new synapse from the neuron, to `destination`, which the neuron asks
// for in a tick. The host adds it at the end of the destination's list (`NeuronContext`) once
// every neuron has run the tick, after the moves of the tick's synapses, and the destination's
// neuron finds it there from the next tick on: its source is the neuron that asked and its
// index `NO_INDEX` (`constants.wesl`), since it isn't one of the source's synapses. Nothing else
// of the network changes: it sends nothing and has no record of its own. A destination outside
// the space is brought back into it, as in `initSynapse`.
struct Connection {
    // Whether the neuron asks for a synapse at all; nothing else counts without it.
    wanted: bool,
    destination: Position,
}

// A neuron as a set-up file sees and returns it: its version byte (0..=255, the low 8 bits are
// kept) and its info bytes.
struct Neuron {
    version: u32,
    info: NeuronInfo,
}

// A synapse as a set-up file sees and returns it. Where it leads is the model's to say
// (`initSynapse`), and is in the context.
struct Synapse {
    version: u32,
    info: SynapseInfo,
}

// What `initSynapse` returns: the neuron the new synapse leads to and its info bytes.
struct SynapseInit {
    destination: Position,
    info: SynapseInfo,
}
