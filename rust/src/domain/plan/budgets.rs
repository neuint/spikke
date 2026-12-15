//! The RAM and GPU budgets of a run: what the user gave, or the defaults of this machine.

use crate::platform::gpu::GpuLimits;

/// Memory budgets in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budgets {
    /// Bytes the GPU may hold.
    pub gpu_bytes: u64,
    /// Bytes the host may hold.
    pub ram_bytes: u64,
}

impl Budgets {
    /// Resolves budgets from overrides or defaults.
    ///
    /// RAM defaults to half of `total_ram`. The GPU defaults to
    /// `max_buffer_size`, or on shared memory to the smaller of that and a
    /// quarter of the RAM budget.
    pub fn resolve(
        limits: &GpuLimits,
        total_ram: u64,
        ram_override: Option<u64>,
        gpu_override: Option<u64>,
    ) -> Budgets {
        let ram_bytes = ram_override.unwrap_or(default_ram_budget(total_ram));
        let gpu_default = if limits.shared_memory {
            limits.max_buffer_size.min(ram_bytes / 4)
        } else {
            limits.max_buffer_size
        };
        Budgets {
            gpu_bytes: gpu_override.unwrap_or(gpu_default),
            ram_bytes,
        }
    }
}

/// The RAM budget of a run given none, on a machine of `total_ram` bytes: half of it.
#[must_use]
pub fn default_ram_budget(total_ram: u64) -> u64 {
    total_ram / 2
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::plan::testing::{self, GIB};

    #[test]
    fn default_budgets() {
        let got = Budgets::resolve(&testing::radeon(), 16 * GIB, None, None);
        assert_eq!(got, testing::budgets(3_221_225_472, 8 * GIB));

        let shared = GpuLimits::new(12 * GIB, 12 * GIB, true);
        let got = Budgets::resolve(&shared, 16 * GIB, None, None);
        assert_eq!(got, testing::budgets(2 * GIB, 8 * GIB));

        let got = Budgets::resolve(&shared, 16 * GIB, Some(4 * GIB), None);
        assert_eq!(got.gpu_bytes, GIB);
        assert_eq!(got.ram_bytes, 4 * GIB);

        let got = Budgets::resolve(&shared, 16 * GIB, None, Some(100));
        assert_eq!(got.gpu_bytes, 100);
    }
}
