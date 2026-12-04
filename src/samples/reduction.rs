use bytemuck::{Pod, Zeroable};

use super::support;
use crate::gpu::{Gpu, Result, Workgroups};

const SOURCE: &str = include_str!("../../shaders/reduction.wgsl");
const N: usize = 1 << 24;
// Must be a power of two for the tree reduction. 256 is the most invocations
// per workgroup that WebGPU's default limits guarantee.
const WORKGROUP_SIZE: usize = 256;
const GROUPS: usize = 256; // partial sums the host adds up

/// Matches `Params` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    n: u32,
}

pub fn run(gpu: &Gpu) -> Result<()> {
    const {
        assert!(
            WORKGROUP_SIZE.is_power_of_two(),
            "tree reduction halves the group"
        )
    };
    let input = support::test_data(N, 5);

    let pipeline = gpu.pipeline(
        SOURCE,
        "reduce_sum",
        &[("WORKGROUP_SIZE", WORKGROUP_SIZE as f64)],
    )?;
    let input_dev = gpu.storage_from(&input);
    let partial_dev = gpu.storage::<f32>(GROUPS);
    let params = gpu.uniform(&Params { n: N as u32 });

    let elapsed = gpu.dispatch(
        &pipeline,
        &[&input_dev, &partial_dev, &params],
        Workgroups {
            x: GROUPS as u32,
            y: 1,
        },
    )?;

    let partial: Vec<f32> = gpu.read(&partial_dev)?;
    let gpu_sum: f64 = partial.iter().map(|&v| v as f64).sum();
    let cpu_sum: f64 = input.iter().map(|&v| v as f64).sum();

    // Float summation order differs between CPU and GPU, so compare loosely.
    let err = (gpu_sum - cpu_sum).abs();
    if err > 1e-3 * (N as f64).sqrt() {
        return Err(format!("reduction: gpu {gpu_sum} vs cpu {cpu_sum} (err {err})").into());
    }
    println!("  sum of {N} elements = {gpu_sum:.4} in {elapsed:?} (CPU {cpu_sum:.4})");
    Ok(())
}
