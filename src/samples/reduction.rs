use opencl3::kernel::{ExecuteKernel, Kernel};
use opencl3::types::cl_uint;

use super::support;
use crate::gpu::{self, Access, Gpu, Result};

const SOURCE: &str = include_str!("../../kernels/reduction.cl");
const N: usize = 1 << 24;
const LOCAL: usize = 256; // must be a power of two for the tree reduction
const GROUPS: usize = 256; // partial sums the host adds up

pub fn run(gpu: &Gpu) -> Result<()> {
    let input = support::test_data(N, 5);

    let program = gpu.build_program(SOURCE, "")?;
    let kernel = Kernel::create(&program, "reduce_sum")?;
    let local = LOCAL.min(kernel.get_work_group_size(gpu.device.id())?);
    let local = 1 << local.ilog2(); // keep it a power of two

    let input_dev = gpu.buffer_from(&input, Access::ReadOnly)?;
    let partial_dev = gpu.buffer::<f32>(GROUPS)?;
    let n = N as cl_uint;

    // SAFETY: argument types and order match the kernel signature; the local
    // buffer holds one float per work-item.
    let event = unsafe {
        ExecuteKernel::new(&kernel)
            .set_arg(&input_dev)
            .set_arg(&partial_dev)
            .set_arg_local_buffer(local * size_of::<f32>())
            .set_arg(&n)
            .set_global_work_size(GROUPS * local)
            .set_local_work_size(local)
            .enqueue_nd_range(&gpu.queue)?
    };
    let elapsed = gpu::kernel_time(&event)?;

    let gpu_sum: f64 = gpu
        .read(&partial_dev, GROUPS)?
        .iter()
        .map(|&v| v as f64)
        .sum();
    let cpu_sum: f64 = input.iter().map(|&v| v as f64).sum();

    // Float summation order differs between CPU and GPU, so compare loosely.
    let err = (gpu_sum - cpu_sum).abs();
    if err > 1e-3 * (N as f64).sqrt() {
        return Err(format!("reduction: gpu {gpu_sum} vs cpu {cpu_sum} (err {err})").into());
    }
    println!("  sum of {N} elements = {gpu_sum:.4} in {elapsed:?} (CPU {cpu_sum:.4})");
    Ok(())
}
