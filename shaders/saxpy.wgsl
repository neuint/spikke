// SAXPY: y[i] = alpha * x[i] + y[i]  (in place on y).
override WORKGROUP_SIZE: u32 = 256u;

struct Params {
    alpha: f32,
    n: u32,
}

@group(0) @binding(0) var<storage, read> x: array<f32>;
@group(0) @binding(1) var<storage, read_write> y: array<f32>;
@group(0) @binding(2) var<uniform> params: Params;

@compute @workgroup_size(WORKGROUP_SIZE)
fn saxpy(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i < params.n) {
        y[i] = params.alpha * x[i] + y[i];
    }
}
