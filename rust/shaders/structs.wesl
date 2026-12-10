import package::constants::{DIMENSIONS_COUNT, NEURON_INFO_SIZE, SYNAPSE_INFO_SIZE};

// Per-chunk scalars; field for field `Params` in `src/chunk_processor.rs`.
struct Params {
    // Neurons in the chunk.
    nodeCount: u32,
    // Synapses per neuron.
    edgesPerNode: u32,
}

// A point of the space: one coordinate per dimension, dimension 0 first.
alias Position = array<u32, DIMENSIONS_COUNT>;

// A neuron's info bytes, one per element (0..=255).
alias NeuronInfo = array<u32, NEURON_INFO_SIZE>;

// A synapse's info bytes, one per element (0..=255).
alias SynapseInfo = array<u32, SYNAPSE_INFO_SIZE>;
