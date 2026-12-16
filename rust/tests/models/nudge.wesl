// A model for tests of neurons that edit synapses (`change`), with results that have a closed
// form. Neuron `n` leads to neuron `n + 1` (wrapping around the space), one synapse each, and
// nothing else happens: no neuron sends, and neither `neuron` nor `synapse` changes a record.
//
// In tick `t` neuron `n` asks for two changes, counting around the space: byte 0 of the info of
// synapse 0 of neuron `n - 1` becomes `10 + t` (k = 0), and that of synapse 0 of neuron `n - 2`
// becomes `20 + t` (k = 1). Neuron 3's second change names synapse 5 of neuron 1 instead, which
// doesn't exist. Neurons are counted by their index in the space, so it runs in a space of any
// number of dimensions.

import package::core::structs::{NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseChange, SynapseContext, SynapseInfo, SynapseInit, SynapseResult};
import package::core::constants::DIMENSIONS_COUNT;
import package::core::api::{getDimensionSize, setSynapseU8};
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
    return NeuronResult(info, 0u);
}

fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult {
    return SynapseResult(Signal(0u, 0), info, context.destination);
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
