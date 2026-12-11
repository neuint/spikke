// Record layout of the graph file's node (neuron) and edge (synapse) sections. Must match
// `src/format.rs`; the `constants` shader test checks that it does.
//
// A neuron's position isn't stored: it follows from the neuron's index (see `bindings.wesl`).
// Likewise a synapse's source neuron follows from the synapse's index: synapse `s` belongs to
// neuron `s / edgesPerNode`.

// Number of dimensions the space uses. The host compiles the shader for the file it runs and
// puts the file's number here (`Model::wgsl_for` in `src/model.rs` replaces this line, which
// must stay exactly as it is); 5 is what `build.rs` and the shader tests compile with.
const DIMENSIONS_COUNT: u32 = 5u;
// Bytes of one coordinate, a little-endian u16: dimension sizes are at most 65 536.
const COORDINATE_SIZE: u32 = 2u;
// Neuron record: version byte, then info bytes.
const NEURON_VERSION_SIZE: u32 = 1u;
const NEURON_INFO_SIZE: u32 = 16u;
const NEURON_SIZE: u32 = NEURON_VERSION_SIZE + NEURON_INFO_SIZE;
// Words a model holds a neuron's info in (`NeuronInfo`): four bytes to a word.
const NEURON_INFO_WORDS: u32 = (NEURON_INFO_SIZE + 3u) / 4u;

// Synapse record: version byte, the position of the neuron it leads to ("to"), then info bytes.
// "To" holds a coordinate for each dimension the space uses (`params.dimensionCount`), so the
// record's size isn't a constant: see `getSynapseSize` in `navigate.wesl`.
const SYNAPSE_VERSION_SIZE: u32 = 1u;
const SYNAPSE_INFO_SIZE: u32 = 5u;
// Words a model holds a synapse's info in (`SynapseInfo`): the last has only the fifth byte.
const SYNAPSE_INFO_WORDS: u32 = (SYNAPSE_INFO_SIZE + 3u) / 4u;

// Words of one outbox record: the receiver's position, a word per coordinate, then the channel
// and the amount. Must match `outbox_record_words` in `src/chunk_processor.rs`.
const OUTBOX_RECORD_SIZE: u32 = DIMENSIONS_COUNT + 2u;
// Words of one record of `incoming`: the receiver's index in the file, the channel, the amount.
const INCOMING_RECORD_SIZE: u32 = 3u;

// Neurons whose state is summed into one block of `digest`, and the words of one sum. Must match
// `BLOCK_NODES` and `BLOCK_WORDS` in `src/digest.rs`.
const DIGEST_BLOCK_SIZE: u32 = 1024u;
const DIGEST_WORDS: u32 = 4u;

// Neurons one invocation of `create` or `tick` handles. Four 17-byte neuron records are 17 whole words, and
// the synapse records of four neurons are whole words whatever a synapse's size (6 + 2·D bytes),
// so no two invocations write the same word and plain (non-atomic) writes don't race.
const NEURONS_PER_INVOCATION: u32 = 4u;
