use opencl3::kernel::{ExecuteKernel, Kernel};
use opencl3::types::cl_uint;

use super::support;
use crate::gpu::{self, Access, Gpu, Result};

const SOURCE: &str = include_str!("../../kernels/saxpy.cl");
const N: usize = 1 << 22;
const LOCAL: usize = 256;

pub fn run(gpu: &Gpu) -> Result<()> {
    let alpha: f32 = 2.5;
    let x = support::test_data(N, 3);
    let y = support::test_data(N, 4);

    let program = gpu.build_program(SOURCE, "")?;
    let kernel = Kernel::create(&program, "saxpy")?;

    let x_dev = gpu.buffer_from(&x, Access::ReadOnly)?;
    let y_dev = gpu.buffer_from(&y, Access::ReadWrite)?; // updated in place
    let n = N as cl_uint;

    // SAFETY: argument types and order match the kernel signature.
    let event = unsafe {
        ExecuteKernel::new(&kernel)
            .set_arg(&alpha)
            .set_arg(&x_dev)
            .set_arg(&y_dev)
            .set_arg(&n)
            .set_global_work_size(gpu::round_up(N, LOCAL))
            .set_local_work_size(LOCAL)
            .enqueue_nd_range(&gpu.queue)?
    };
    let elapsed = gpu::kernel_time(&event)?;

    let got = gpu.read(&y_dev, N)?;
    let want: Vec<f32> = x.iter().zip(&y).map(|(x, y)| alpha * x + y).collect();
    support::check_close("saxpy", &got, &want, 1e-5)?;

    println!("  {N} elements in {elapsed:?}, results match CPU");
    Ok(())
}
