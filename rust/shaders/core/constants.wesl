// Record layout of the graph file's node (neuron) and edge (synapse) sections. Must match
// `src/domain/format`; the `constants` shader test checks that it does.
//
// A neuron's position isn't stored: it follows from the neuron's index (see `bindings.wesl`).
// Likewise a synapse's source neuron follows from the synapse's index: synapse `s` belongs to
// neuron `s / edgesPerNode`.

// Number of dimensions the space uses. The host compiles the shader for the file it runs and
// puts the file's number here (`Model::wgsl_for` in `src/domain/model` replaces this line, which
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

// The `synapseTarget` section (see `src/domain/synapse_target`): a u64 "first empty byte", a u64
// head for each neuron of the file, then entries of the source's coordinates (a u16 each, as in
// a synapse's "to"), the synapse's index (u32) and a u64 link to the next entry of the list, 0
// for the last. Every value is little-endian. The GPU holds a view of it, the same layout made
// for the neurons of one chunk (the u64 its length, then a head for each of them), which is less
// than 4 GiB, so the shader reads only the low word of a link. Must match `HEADS_START`,
// `NO_INDEX` and `entry_bytes` there.
const INCOMING_HEADS_START: u32 = 8u;
const INCOMING_INDEX_SIZE: u32 = 4u;
const INCOMING_LINK_SIZE: u32 = 8u;
// The index of an entry added by `connect`: a synapse that isn't one of its source's.
const NO_INDEX: u32 = 0xFFFFFFFFu;

// Words of one outbox record: the receiver's position, a word per coordinate, then the channel
// and the amount. Must match `outbox_record_words` in `src/engine/chunk_processor`.
const OUTBOX_RECORD_SIZE: u32 = DIMENSIONS_COUNT + 2u;
// Words of one record of the edit outbox (`edits`): the position of the synapse's source, its
// index, the flags (1: set the info, 2: set the destination), the two info words, the
// destination's position, the index in the file of the neuron that asked, and `k`. Must match
// `record_words` in `src/domain/edit.rs`.
const EDIT_RECORD_SIZE: u32 = 2u * DIMENSIONS_COUNT + 6u;
// Words of one record of the connect outbox (`connects`): the destination's position, then the
// index in the file of the neuron that asked. Must match `connect_record_words` in
// `src/engine/chunk_processor`.
const CONNECT_RECORD_SIZE: u32 = DIMENSIONS_COUNT + 1u;
// Words of one record of `incoming`: the receiver's index in the file, the channel, the amount.
const INCOMING_RECORD_SIZE: u32 = 3u;

// Neurons whose state is summed into one block of `digest`, and the words of one sum. Must match
// `BLOCK_NODES` and `BLOCK_WORDS` in `src/domain/digest.rs`.
const DIGEST_BLOCK_SIZE: u32 = 1024u;
const DIGEST_WORDS: u32 = 4u;

// Neurons one invocation of `create` or `tick` handles. Four 17-byte neuron records are 17 whole words, and
// the synapse records of four neurons are whole words whatever a synapse's size (6 + 2·D bytes),
// so no two invocations write the same word and plain (non-atomic) writes don't race.
const NEURONS_PER_INVOCATION: u32 = 4u;
