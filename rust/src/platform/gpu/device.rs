//! One WebGPU device with its queue: picking the adapter, and the error scopes that turn a
//! failed allocation or a validation error into an error instead of a panic.

use wgpu::{
    AdapterInfo, Device, DeviceDescriptor, DeviceType, ErrorFilter, Features, Instance,
    InstanceDescriptor, PowerPreference, Queue, RequestAdapterOptions,
};

use crate::platform::error::Result;
use crate::platform::gpu::adapters;
use crate::platform::gpu::limits::GpuLimits;

/// One WebGPU device with its queue, and whether it can time dispatches with
/// timestamp queries.
pub struct Gpu {
    pub device: Device,
    pub queue: Queue,
    info: AdapterInfo,
    pub(super) timestamps: bool,
}

impl Gpu {
    /// Opens a device on an adapter. With `adapter_name`, uses the one adapter
    /// whose [`print_adapters`] line contains it (any case; see
    /// [`match_adapter`]); without, the high-performance adapter (usually the
    /// discrete or only GPU), which may also be a software adapter on machines
    /// without one. Set `WGPU_BACKEND` (e.g. `vulkan`, `metal`, `dx12`) to
    /// force a backend.
    pub fn try_new(adapter_name: Option<&str>) -> Result<Self> {
        let instance = Instance::new(InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = match adapter_name {
            Some(name) => {
                let mut adapters = adapters::adapters(&instance);
                let described: Vec<(String, String)> = adapters
                    .iter()
                    .map(|adapter| {
                        let info = adapter.get_info();
                        let line = adapters::describe_adapter(&info);
                        (info.name, line)
                    })
                    .collect();
                let index = adapters::match_adapter(name, &described)?;
                adapters.swap_remove(index)
            }
            None => pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
                power_preference: PowerPreference::HighPerformance,
                ..Default::default()
            }))?,
        };

        // Timestamp queries are optional in WebGPU; fall back to wall-clock
        // timing when the adapter lacks them.
        let timestamps = adapter.features().contains(Features::TIMESTAMP_QUERY);
        let required_features = if timestamps {
            Features::TIMESTAMP_QUERY
        } else {
            Features::empty()
        };
        // The adapter's own limits, not WebGPU's portable defaults: buffers
        // scale with the CLI arguments, so allow as much as the hardware does.
        let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
            label: Some("spikke"),
            required_features,
            required_limits: adapter.limits(),
            ..Default::default()
        }))?;
        Ok(Self {
            device,
            queue,
            info: adapter.get_info(),
            timestamps,
        })
    }

    /// Runs `step` inside out-of-memory and validation error scopes, so a failed allocation (or
    /// a bad call) becomes an error naming `what` instead of a panic in wgpu's default handler.
    pub(super) fn catch<T>(&self, what: &str, step: impl FnOnce() -> T) -> Result<T> {
        let out_of_memory = self.device.push_error_scope(ErrorFilter::OutOfMemory);
        let validation = self.device.push_error_scope(ErrorFilter::Validation);
        let value = step();
        // Scopes pop in reverse order.
        let invalid = pollster::block_on(validation.pop());
        let no_memory = pollster::block_on(out_of_memory.pop());
        match no_memory.or(invalid) {
            Some(err) => Err(format!("{what} failed: {err}").into()),
            None => Ok(value),
        }
    }

    /// Limits for planning chunk sizes. Integrated GPUs and software adapters
    /// share memory with the host.
    pub fn plan_limits(&self) -> GpuLimits {
        let limits = self.device.limits();
        GpuLimits::new(
            limits.max_storage_buffer_binding_size,
            limits.max_buffer_size,
            matches!(
                self.info.device_type,
                DeviceType::IntegratedGpu | DeviceType::Cpu
            ),
        )
    }

    /// One-line summary of the device, for logs.
    pub fn describe(&self) -> String {
        let timing = if self.timestamps {
            "timestamp queries"
        } else {
            "wall clock (no timestamp queries)"
        };
        format!(
            "{}, timing: {timing}",
            adapters::describe_adapter(&self.info)
        )
    }
}
