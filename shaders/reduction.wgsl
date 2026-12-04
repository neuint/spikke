// Parallel sum reduction, stage 1.
// Each workgroup sums its slice into workgroup memory with a tree reduction
// and writes a single partial sum. The host adds the (few) partial sums.

// Must be a power of two for the tree reduction.
override WORKGROUP_SIZE: u32 = 256u;

struct Params {
    n: u32,
}

@group(0) @binding(0) var<storage, read> input: array<f32>;
@group(0) @binding(1) var<storage, read_write> partial_sums: array<f32>;
@group(0) @binding(2) var<uniform> params: Params;

var<workgroup> scratch: array<f32, WORKGROUP_SIZE>;

@compute @workgroup_size(WORKGROUP_SIZE)
fn reduce_sum(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(local_invocation_index) lid: u32,
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    // Grid-stride loop: each invocation accumulates several elements first,
    // so the dispatch can be much smaller than n.
    let stride = groups.x * WORKGROUP_SIZE;
    var acc = 0.0;
    for (var i = gid.x; i < params.n; i += stride) {
        acc += input[i];
    }
    scratch[lid] = acc;
    workgroupBarrier();

    // Tree reduction in workgroup memory.
    for (var offset = WORKGROUP_SIZE / 2u; offset > 0u; offset >>= 1u) {
        if (lid < offset) {
            scratch[lid] += scratch[lid + offset];
        }
        workgroupBarrier();
    }

    if (lid == 0u) {
        partial_sums[group.x] = scratch[0];
    }
}
