use opencl3::kernel::{ExecuteKernel, Kernel};
use opencl3::types::cl_uint;

use super::support;
use crate::gpu::{self, Access, Gpu, Result};

const SOURCE: &str = include_str!("../../kernels/vector_add.cl");
const N: usize = 1 << 22;
const LOCAL: usize = 256;

pub fn run(gpu: &Gpu) -> Result<()> {
    let a = support::test_data(N, 1);
    let b = support::test_data(N, 2);

    let program = gpu.build_program(SOURCE, "")?;
    let kernel = Kernel::create(&program, "vector_add")?;

    let a_dev = gpu.buffer_from(&a, Access::ReadOnly)?;
    let b_dev = gpu.buffer_from(&b, Access::ReadOnly)?;
    let c_dev = gpu.buffer::<f32>(N)?;
    let n = N as cl_uint;

    // SAFETY: argument types and order match the kernel signature.
    let event = unsafe {
        ExecuteKernel::new(&kernel)
            .set_arg(&a_dev)
            .set_arg(&b_dev)
            .set_arg(&c_dev)
            .set_arg(&n)
            .set_global_work_size(gpu::round_up(N, LOCAL))
            .set_local_work_size(LOCAL)
            .enqueue_nd_range(&gpu.queue)?
    };
    let elapsed = gpu::kernel_time(&event)?;

    let c = gpu.read(&c_dev, N)?;
    let want: Vec<f32> = a.iter().zip(&b).map(|(x, y)| x + y).collect();
    support::check_close("vector-add", &c, &want, 1e-6)?;

    println!("  {N} elements in {elapsed:?}, results match CPU");
    Ok(())
}
