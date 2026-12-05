// One invocation per node of the current chunk. Chunk-local node n owns its
// 12-byte record (3 words at word offset 3 * n) in `nodes`. `edges` holds the
// chunk's 14-byte edge records; the placeholder doesn't touch them yet.

import package::test::test;

override WORKGROUP_SIZE: u32 = 256u;

struct Params {
    node_count: u32,
    edges_per_node: u32,
    // Low 32 bits of the global index of the chunk's first node.
    first_node_low: u32,
    _pad: u32,
}

@group(0) @binding(0) var<storage, read_write> nodes: array<u32>;
@group(0) @binding(1) var<storage, read_write> edges: array<u32>;
@group(0) @binding(2) var<uniform> params: Params;

@compute @workgroup_size(WORKGROUP_SIZE)
fn process(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    // Large dispatches are spread over a 2D grid (see `Gpu::dispatch`).
    let n = gid.x + gid.y * groups.x * WORKGROUP_SIZE;
    if (n >= params.node_count) {
        return;
    }

    // Placeholder: stamp the global index (wrapping) and count the runs.
    nodes[3u * n] = params.first_node_low + n;
    nodes[3u * n + 1u] += 1u;

    test(1u);
    // Keeps `edges` in the pipeline layout until the real work uses it.
    _ = arrayLength(&edges);
}
