// A model for tests of edits of synapses (`change`) that move synapses across the parts of a
// network, on top of synapses that change their own info in every tick, with results that have a
// closed form in a space of 8 neurons (any number of dimensions). Neuron `n` leads to neuron
// `n + 1` (wrapping around the space), one synapse each, and every synapse sends 1 on channel 0 in
// every tick. A neuron adds what it reads to the `i32` of its info bytes 0..4.
//
// In tick `t` every synapse sets byte 1 of its info to `t + 1` and keeps the rest. Every even
// neuron `n` asks for two edits:
// - k = 0: synapse 0 of neuron `n + 4` (half the space ahead: the other half of the network) leads
//   to neuron `n + 6` from the next tick on: a synapse of the other part, and two of them (of
//   neurons 2 and 6) lead into the other part then.
// - k = 1: the info of synapse 0 of neuron `n + 1` becomes byte 0 `100 + t`, byte 1 200 and the
//   rest 0. It is applied after what `synapse` made of it, so it wins.
// Odd neurons ask for nothing.
//
// So after `T >= 2` ticks: the synapse of an even neuron `m` leads to `m + 2` and its info is
// byte 1 `T`; that of an odd neuron leads to `m + 1` and its info is `100 + T - 1`, 200. Tick 0
// sends 1 to every neuron; from tick 1 on an even neuron gets 2 a tick (from `m - 1` and `m - 2`)
// and an odd one nothing. A neuron reads the sends of ticks `0..T - 1`: an even one has read
// `1 + 2 (T - 2)`, an odd one 1, and its inbox holds 2 or 0.

import package::core::structs::{NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseChange, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};
import package::core::constants::DIMENSIONS_COUNT;
import package::core::api::{getDimensionSize, getNeuronI32, setNeuronI32, setSynapseU8};
import package::core::navigate::{getNeuronIndex, positionAfter};

const CHANNELS: u32 = 1u;
const CHANGES: u32 = 2u;

fn initNeuron(context: NeuronContext) -> NeuronInfo {
    var info: NeuronInfo;
    return info;
}

fn initSynapse(context: SynapseContext) -> SynapseInit {
    var info: SynapseInfo;
    return SynapseInit(positionAfter(context.source, 1u), info);
}

fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult {
    var next = info;
    var received = inbox;
    setNeuronI32(&next, 0u, getNeuronI32(info, 0u) + received[0]);
    return NeuronResult(next, 0u);
}

fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult {
    var next = info;
    setSynapseU8(&next, 1u, context.tick + 1u);
    return SynapseResult(Signal(0u, 1), next, context.destination);
}

fn change(info: NeuronInfo, output: u32, context: NeuronContext, k: u32) -> SynapseChange {
    var edit: SynapseChange;
    if (getNeuronIndex(context.position) % 2u != 0u) {
        return edit;
    }
    var neurons = 1u;
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        neurons *= getDimensionSize(d);
    }
    edit.wanted = true;
    edit.index = 0u;
    if (k == 0u) {
        edit.source = positionAfter(context.position, neurons / 2u);
        edit.setDestination = true;
        edit.destination = positionAfter(context.position, neurons / 2u + 2u);
    } else {
        edit.source = positionAfter(context.position, 1u);
        edit.setInfo = true;
        setSynapseU8(&edit.info, 0u, 100u + context.tick);
        setSynapseU8(&edit.info, 1u, 200u);
    }
    return edit;
}
