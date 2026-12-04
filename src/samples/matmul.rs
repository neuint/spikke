use bytemuck::{Pod, Zeroable};

use super::support;
use crate::gpu::{self, Gpu, Result, Workgroups};

const SOURCE: &str = include_str!("../../shaders/matmul.wgsl");
// Deliberately not multiples of TILE, to exercise the edge handling.
const M: usize = 500;
const N: usize = 700;
const K: usize = 300;
// TILE * TILE invocations per workgroup: 16 keeps it at WebGPU's default 256.
const TILE: usize = 16;

/// Matches `Params` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    m: u32,
    n: u32,
    k: u32,
}

pub fn run(gpu: &Gpu) -> Result<()> {
    let a = support::test_data(M * K, 6);
    let b = support::test_data(K * N, 7);

    let pipeline = gpu.pipeline(SOURCE, "matmul", &[("TILE", TILE as f64)])?;
    let a_dev = gpu.storage_from(&a);
    let b_dev = gpu.storage_from(&b);
    let c_dev = gpu.storage::<f32>(M * N);
    let params = gpu.uniform(&Params {
        m: M as u32,
        n: N as u32,
        k: K as u32,
    });

    // x = columns, y = rows.
    let elapsed = gpu.dispatch(
        &pipeline,
        &[&a_dev, &b_dev, &c_dev, &params],
        Workgroups {
            x: gpu::group_count(N, TILE),
            y: gpu::group_count(M, TILE),
        },
    )?;

    let got: Vec<f32> = gpu.read(&c_dev)?;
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
