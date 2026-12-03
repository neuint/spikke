use opencl3::kernel::{ExecuteKernel, Kernel};
use opencl3::types::cl_uint;

use super::support;
use crate::gpu::{self, Access, Gpu, Result};

const SOURCE: &str = include_str!("../../kernels/matmul.cl");
// Deliberately not multiples of TILE, to exercise the edge handling.
const M: usize = 500;
const N: usize = 700;
const K: usize = 300;
const TILE: usize = 16;

pub fn run(gpu: &Gpu) -> Result<()> {
    let a = support::test_data(M * K, 6);
    let b = support::test_data(K * N, 7);

    let program = gpu.build_program(SOURCE, &format!("-DTILE={TILE}"))?;
    let kernel = Kernel::create(&program, "matmul")?;

    let a_dev = gpu.buffer_from(&a, Access::ReadOnly)?;
    let b_dev = gpu.buffer_from(&b, Access::ReadOnly)?;
    let c_dev = gpu.buffer::<f32>(M * N)?;
    let (m, n, k) = (M as cl_uint, N as cl_uint, K as cl_uint);

    // 2D NDRange: dimension 0 = columns, dimension 1 = rows.
    // SAFETY: argument types and order match the kernel signature.
    let event = unsafe {
        ExecuteKernel::new(&kernel)
            .set_arg(&a_dev)
            .set_arg(&b_dev)
            .set_arg(&c_dev)
            .set_arg(&m)
            .set_arg(&n)
            .set_arg(&k)
            .set_global_work_sizes(&[gpu::round_up(N, TILE), gpu::round_up(M, TILE)])
            .set_local_work_sizes(&[TILE, TILE])
            .enqueue_nd_range(&gpu.queue)?
    };
    let elapsed = gpu::kernel_time(&event)?;

    let got = gpu.read(&c_dev, M * N)?;
    support::check_close("matmul", &got, &cpu_matmul(&a, &b), 1e-4)?;

    let gflops = 2.0 * (M * N * K) as f64 / elapsed.as_secs_f64() / 1e9;
    println!("  {M}x{K} * {K}x{N} in {elapsed:?} ({gflops:.1} GFLOP/s), results match CPU");
    Ok(())
}

fn cpu_matmul(a: &[f32], b: &[f32]) -> Vec<f32> {
    let mut c = vec![0.0f32; M * N];
    for i in 0..M {
        for p in 0..K {
            let a_ip = a[i * K + p];
            for j in 0..N {
                c[i * N + j] += a_ip * b[p * N + j];
            }
        }
    }
    c
}
