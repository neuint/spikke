// One invocation per node. Node i owns:
//   - its 12-byte node record in `nodes` (3 words at word offset 3 * i),
//   - edges_per_node 14-byte edge records in `edges`, bytes
//     [14 * i * edges_per_node, 14 * (i + 1) * edges_per_node).
// 14 bytes isn't a whole number of words, so edge records are packed bytes in
// u32 words: neighbouring edges (and neighbouring nodes' edge ranges, when
// edges_per_node is odd) share a word, and writes there must not race.
override WORKGROUP_SIZE: u32 = 256u;

struct Params {
    node_count: u32,
    edges_per_node: u32,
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
    let node = gid.x + gid.y * groups.x * WORKGROUP_SIZE;
    if (node >= params.node_count) {
        return;
    }

    // Placeholder until the real work lands: stamp the node's record with its
    // index so the host can check that every invocation ran.
    nodes[3u * node] = node;
    // Keeps `edges` in the pipeline layout until the real work uses it.
    _ = arrayLength(&edges);
}
