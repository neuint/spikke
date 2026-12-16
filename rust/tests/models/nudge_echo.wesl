// A model for tests that the edits of synapses (`change`) reach the copy of the synapses a tick
// reads, also where the synapses stay on the GPU from one tick to the next. Wired and edited like
// `nudge.wesl`: neuron `n` leads to neuron `n + 1` (wrapping around the space), one synapse each,
// and in tick `t` neuron `n` sets byte 0 of the info of synapse 0 of neuron `n - 1` to `10 + t`
// (k = 0) and of neuron `n - 2` to `20 + t` (k = 1); neuron 3's second change names synapse 5 of
// neuron 1 instead, which doesn't exist.
//
// Unlike `nudge.wesl`, a synapse sends byte 0 of its info on channel 0 in every tick, and a
// neuron adds what it reads to the `i32` of its info bytes 0..4. So the node records say which
// info each synapse had when a tick read it: a tick that read a synapse from before the last
// edits gives other node bytes.

import package::core::structs::{NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseChange, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};
import package::core::constants::DIMENSIONS_COUNT;
import package::core::api::{getDimensionSize, getNeuronI32, getSynapseU8, setNeuronI32, setSynapseU8};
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
    return SynapseResult(Signal(0u, i32(getSynapseU8(info, 0u))), info, context.destination);
}

fn change(info: NeuronInfo, output: u32, context: NeuronContext, k: u32) -> SynapseChange {
    var neurons = 1u;
    for (var d = 0u; d < DIMENSIONS_COUNT; d++) {
        neurons *= getDimensionSize(d);
    }
    var edit: SynapseChange;
    edit.wanted = true;
    // `k + 1` neurons back is a round of the space less that, forward.
    edit.source = positionAfter(context.position, neurons - 1u - k);
    edit.index = 0u;
    if (getNeuronIndex(context.position) == 3u && k == 1u) {
        edit.index = 5u;
    }
    edit.setInfo = true;
    setSynapseU8(&edit.info, 0u, 10u + 10u * k + context.tick);
    return edit;
}
