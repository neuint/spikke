//! Helpers shared by the samples: CPU-vs-GPU comparison and test data.

use crate::gpu::Result;

/// Fails if any element differs from the reference by more than `tol`
/// (relative to the reference's magnitude, with an absolute floor of 1).
pub fn check_close(name: &str, got: &[f32], want: &[f32], tol: f32) -> Result<()> {
    if got.len() != want.len() {
        return Err(format!("{name}: length {} != {}", got.len(), want.len()).into());
    }
    for (i, (&g, &w)) in got.iter().zip(want).enumerate() {
        if (g - w).abs() > tol * w.abs().max(1.0) {
            return Err(format!("{name}: mismatch at {i}: got {g}, want {w}").into());
        }
    }
    Ok(())
}

/// Deterministic pseudo-random input in [-1, 1) without extra dependencies.
pub fn test_data(len: usize, seed: u32) -> Vec<f32> {
    let mut state = seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453) | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state >> 8) as f32 / (1u32 << 23) as f32 - 1.0
        })
        .collect()
}
