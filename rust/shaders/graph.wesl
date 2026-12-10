// The compute shader the host runs over each chunk of consecutive neurons (see `navigate.wesl`
// for the record layout and the space they live in).
//
// For now the work is a placeholder that leaves a checkable mark: every neuron increments its
// version byte and the version byte of each of its synapses (wrapping at 256). Info bytes and
// synapse targets are kept.

import package::constants::NEURONS_PER_INVOCATION;
import package::bindings::{dimensions, firstPosition, params};
import package::navigate::{getNeuronVersion, getSynapseIndex, getSynapseVersion, setNeuronVersion, setSynapseVersion};

override WORKGROUP_SIZE: u32 = 256u;

// One invocation per `NEURONS_PER_INVOCATION` consecutive neurons of the chunk, so that each
// invocation owns the whole words its neuron records cover, and the synapses of its neurons.
@compute @workgroup_size(WORKGROUP_SIZE)
fn process(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    // Keeps the space in the pipeline layout (the host binds every buffer) until the real work
    // uses it.
    _ = dimensions[0];
    _ = firstPosition[0];

    // Large dispatches are spread over a 2D grid (see `Gpu::dispatch`).
    let invocation = gid.x + gid.y * groups.x * WORKGROUP_SIZE;
    let invocations = (params.nodeCount + NEURONS_PER_INVOCATION - 1u) / NEURONS_PER_INVOCATION;
    if (invocation >= invocations) {
        return;
    }

    let first = invocation * NEURONS_PER_INVOCATION;
    let end = min(first + NEURONS_PER_INVOCATION, params.nodeCount);
    for (var n = first; n < end; n++) {
        setNeuronVersion(n, getNeuronVersion(n) + 1u);
        for (var i = 0u; i < params.edgesPerNode; i++) {
            let s = getSynapseIndex(n, i);
            setSynapseVersion(s, getSynapseVersion(s) + 1u);
        }
    }
}
