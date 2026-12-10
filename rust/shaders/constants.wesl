// Record layout of the graph file's node (neuron) and edge (synapse) sections. Must match
// `src/format.rs`; the `constants` shader test checks that it does.
//
// A neuron's position isn't stored: it follows from the neuron's index (see `bindings.wesl`).
// Likewise a synapse's source neuron follows from the synapse's index: synapse `s` belongs to
// neuron `s / edgesPerNode`.

// Number of dimensions of the space the neurons live in.
const DIMENSIONS_COUNT: u32 = 5u;
// Bytes of one coordinate, a little-endian u16: dimension sizes are at most 65 536.
const COORDINATE_SIZE: u32 = 2u;
// Bytes of a position: one coordinate per dimension.
const POSITION_SIZE: u32 = DIMENSIONS_COUNT * COORDINATE_SIZE;

// Neuron record: version byte, then info bytes.
const NEURON_VERSION_SIZE: u32 = 1u;
const NEURON_INFO_SIZE: u32 = 16u;
const NEURON_SIZE: u32 = NEURON_VERSION_SIZE + NEURON_INFO_SIZE;

// Synapse record: version byte, the position of the neuron it leads to ("to"), then info bytes.
const SYNAPSE_VERSION_SIZE: u32 = 1u;
const SYNAPSE_TO_SIZE: u32 = POSITION_SIZE;
const SYNAPSE_INFO_SIZE: u32 = 5u;
const SYNAPSE_SIZE: u32 = SYNAPSE_VERSION_SIZE + SYNAPSE_TO_SIZE + SYNAPSE_INFO_SIZE;

// Neurons one `process` invocation handles. Four 17-byte neuron records are 17 whole words, and
// every 16-byte synapse record is 4 whole words, so no two invocations write the same word and
// plain (non-atomic) writes don't race.
const NEURONS_PER_INVOCATION: u32 = 4u;
