// One invocation per node of the current chunk. Chunk-local node n owns its
// 12-byte record (3 words at word offset 3 * n) in `nodes`. `edges` holds the
// chunk's 14-byte edge records; the placeholder doesn't touch them yet.

import package::structs::Params;

override WORKGROUP_SIZE: u32 = 256u;

@group(0) @binding(0) var<storage, read_write> dimentions: array<u32>;
@group(0) @binding(0) var<storage, read_write> position: array<u32>;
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
    if (n >= params.nodeCount) {
        return;
    }

    // Keeps `edges` in the pipeline layout until the real work uses it.
    _ = arrayLength(&edges);
}
