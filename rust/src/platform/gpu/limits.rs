//! The limits of a GPU that decide how large a buffer and a binding may be.

/// Largest storage binding the shaders can index with `u32` words: 4 GiB - 4.
const MAX_BINDING_BYTES: u64 = 4_294_967_292;

/// GPU limits that matter for planning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpuLimits {
    /// Largest single storage binding, in bytes.
    pub binding_cap: u64,
    /// Largest single buffer, in bytes.
    pub max_buffer_size: u64,
    /// Whether the GPU shares memory with the CPU (GPU buffers count against RAM).
    pub shared_memory: bool,
}

impl GpuLimits {
    /// Builds limits; `binding_cap` is the smaller of both device limits and 4 GiB - 4.
    pub fn new(
        max_storage_buffer_binding_size: u64,
        max_buffer_size: u64,
        shared_memory: bool,
    ) -> GpuLimits {
        GpuLimits {
            binding_cap: max_storage_buffer_binding_size
                .min(max_buffer_size)
                .min(MAX_BINDING_BYTES),
            max_buffer_size,
            shared_memory,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    #[test]
    fn binding_cap_clamped_to_u32_words() {
        assert_eq!(
            GpuLimits::new(48 * GIB, 48 * GIB, true).binding_cap,
            4_294_967_292
        );
    }
}
