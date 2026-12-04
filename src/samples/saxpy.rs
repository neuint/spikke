use bytemuck::{Pod, Zeroable};

use super::support;
use crate::gpu::{self, Gpu, Result, Workgroups};

const SOURCE: &str = include_str!("../../shaders/saxpy.wgsl");
const N: usize = 1 << 22;
const WORKGROUP_SIZE: usize = 256;

/// Matches `Params` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    alpha: f32,
    n: u32,
}

pub fn run(gpu: &Gpu) -> Result<()> {
    let alpha: f32 = 2.5;
    let x = support::test_data(N, 3);
    let y = support::test_data(N, 4);

    let pipeline = gpu.pipeline(
        SOURCE,
        "saxpy",
        &[("WORKGROUP_SIZE", WORKGROUP_SIZE as f64)],
    )?;
    let x_dev = gpu.storage_from(&x);
    let y_dev = gpu.storage_from(&y); // updated in place
    let params = gpu.uniform(&Params { alpha, n: N as u32 });

    let elapsed = gpu.dispatch(
        &pipeline,
        &[&x_dev, &y_dev, &params],
        Workgroups {
            x: gpu::group_count(N, WORKGROUP_SIZE),
            y: 1,
        },
    )?;

    let got: Vec<f32> = gpu.read(&y_dev)?;
    let want: Vec<f32> = x.iter().zip(&y).map(|(x, y)| alpha * x + y).collect();
    support::check_close("saxpy", &got, &want, 1e-5)?;

    println!("  {N} elements in {elapsed:?}, results match CPU");
    Ok(())
}
