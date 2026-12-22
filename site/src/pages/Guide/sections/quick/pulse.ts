/**
 * The model of the guide's quick start, as the reader saves it: `rust/tests/models/pulse.wesl`,
 * character for character. The test of `../../tests/` holds the two together, and an end-to-end
 * test of `rust/tests/cli.rs` runs the file as the quick start says, so change them together.
 */
export const PULSE = `// A pulse that travels around a ring: every neuron leads to the next one, a neuron that holds a
// charge fires, and its synapse passes the charge on. The first neuron starts with one.
//
// Neuron info: bytes 0..4 the charge the neuron starts with (i32), bytes 4..8 how many times it
// has fired (i32), the rest unused.
// Synapse info: unused.

import package::core::structs::{NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};
import package::core::api::{getCoordinate, getNeuronI32, setNeuronI32};
import package::core::navigate::positionAfter;

// One inbox value per neuron: the charge it was sent.
const CHANNELS: u32 = 1u;

// The first neuron of the line starts with a charge of 1, the others with none.
fn initNeuron(context: NeuronContext) -> NeuronInfo {
    var info: NeuronInfo;
    if (getCoordinate(context.position, 0u) == 0u) {
        setNeuronI32(&info, 0u, 1);
    }
    return info;
}

// A synapse leads to the neuron after its own; the last neuron's leads back to the first.
fn initSynapse(context: SynapseContext) -> SynapseInit {
    var info: SynapseInfo;
    return SynapseInit(positionAfter(context.source, 1u), info);
}

// A neuron that holds a charge, its own or one it was sent, fires: it counts that, and is empty
// again.
fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult {
    var next = info;
    var output = 0u;
    if (getNeuronI32(info, 0u) + inbox[0] > 0) {
        output = 1u;
        setNeuronI32(&next, 4u, getNeuronI32(info, 4u) + 1);
    }
    setNeuronI32(&next, 0u, 0);
    return NeuronResult(next, output);
}

// The synapse of a neuron that fired sends 1 to the neuron it leads to.
fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult {
    return SynapseResult(Signal(0u, i32(output)), info, context.destination);
}`;

/** What the recording of the quick start's 12 ticks prints: a row a tick, a column a neuron. */
export const FIRED = Array.from({ length: 12 }, (_, tick) =>
  Array.from({ length: 8 }, (_, neuron) => (neuron === tick % 8 ? 1 : 0)).join(' '),
).join('\n');
