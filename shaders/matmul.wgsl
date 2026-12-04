// Tiled matrix multiply: C[M x N] = A[M x K] * B[K x N], row-major.
// Each workgroup loads TILE x TILE blocks of A and B into workgroup memory so
// every global element is read once per tile instead of once per output.
override TILE: u32 = 16u;

struct Params {
    m: u32,
    n: u32,
    k: u32,
}

@group(0) @binding(0) var<storage, read> a: array<f32>;
@group(0) @binding(1) var<storage, read> b: array<f32>;
@group(0) @binding(2) var<storage, read_write> c: array<f32>;
@group(0) @binding(3) var<uniform> params: Params;

// Row-major TILE x TILE blocks, flattened: override-sized arrays can't nest.
var<workgroup> a_tile: array<f32, TILE * TILE>;
var<workgroup> b_tile: array<f32, TILE * TILE>;

@compute @workgroup_size(TILE, TILE)
fn matmul(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(local_invocation_id) lid: vec3<u32>,
) {
    let col = gid.x;
    let row = gid.y;
    let lc = lid.x;
    let lr = lid.y;

    var acc = 0.0;
    let tiles = (params.k + TILE - 1u) / TILE;
    for (var t = 0u; t < tiles; t++) {
        let a_col = t * TILE + lc;
        let b_row = t * TILE + lr;
        // Pad edge tiles with zeros so every invocation still hits the barriers.
        var a_value = 0.0;
        if (row < params.m && a_col < params.k) {
            a_value = a[row * params.k + a_col];
        }
        var b_value = 0.0;
        if (b_row < params.k && col < params.n) {
            b_value = b[b_row * params.n + col];
        }
        a_tile[lr * TILE + lc] = a_value;
        b_tile[lr * TILE + lc] = b_value;
        workgroupBarrier();

        for (var k = 0u; k < TILE; k++) {
            acc += a_tile[lr * TILE + k] * b_tile[k * TILE + lc];
        }
        workgroupBarrier();
    }

    if (row < params.m && col < params.n) {
        c[row * params.n + col] = acc;
    }
}
