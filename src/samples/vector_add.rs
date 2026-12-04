use bytemuck::{Pod, Zeroable};

use super::support;
use crate::gpu::{self, Gpu, Result, Workgroups};

const SOURCE: &str = include_str!("../../shaders/vector_add.wgsl");
const N: usize = 1 << 22;
const WORKGROUP_SIZE: usize = 256;

/// Matches `Params` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    n: u32,
}

pub fn run(gpu: &Gpu) -> Result<()> {
    let a = support::test_data(N, 1);
    let b = support::test_data(N, 2);

    let pipeline = gpu.pipeline(
        SOURCE,
        "vector_add",
        &[("WORKGROUP_SIZE", WORKGROUP_SIZE as f64)],
    )?;
    let a_dev = gpu.storage_from(&a);
    let b_dev = gpu.storage_from(&b);
    let c_dev = gpu.storage::<f32>(N);
    let params = gpu.uniform(&Params { n: N as u32 });

    let elapsed = gpu.dispatch(
        &pipeline,
        &[&a_dev, &b_dev, &c_dev, &params],
        Workgroups {
            x: gpu::group_count(N, WORKGROUP_SIZE),
            y: 1,
        },
    )?;

    let c: Vec<f32> = gpu.read(&c_dev)?;
    let want: Vec<f32> = a.iter().zip(&b).map(|(x, y)| x + y).collect();
    support::check_close("vector-add", &c, &want, 1e-6)?;

    println!("  {N} elements in {elapsed:?}, results match CPU");
    Ok(())
}
