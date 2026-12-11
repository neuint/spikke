//! Thin layer over `wgpu` (WebGPU) for the compute job: adapter and
//! device selection, compute pipeline creation with readable shader errors,
//! buffer helpers, and GPU-side timing of a dispatch.
//!
//! wgpu's API is asynchronous; this is a CLI, so every future is driven to
//! completion on the spot with `pollster::block_on`.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::plan::GpuLimits;
use bytemuck::Pod;
use wgpu::{
    Adapter, AdapterInfo, BindGroupDescriptor, BindGroupEntry, Buffer, BufferDescriptor,
    BufferUsages, CommandEncoderDescriptor, ComputePassDescriptor, ComputePassTimestampWrites,
    ComputePipeline, ComputePipelineDescriptor, Device, DeviceDescriptor, DeviceType, ErrorFilter,
    Features, Instance, InstanceDescriptor, Limits, MapMode, PipelineCompilationOptions, PollType,
    PowerPreference, QuerySetDescriptor, QueryType, Queue, RequestAdapterOptions,
    ShaderModuleDescriptor, ShaderSource,
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// One WebGPU device with its queue, and whether it can time dispatches with
/// timestamp queries.
pub struct Gpu {
    pub device: Device,
    pub queue: Queue,
    info: AdapterInfo,
    timestamps: bool,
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
                let mut adapters = adapters(&instance);
                let described: Vec<(String, String)> = adapters
                    .iter()
                    .map(|adapter| {
                        let info = adapter.get_info();
                        let line = describe_adapter(&info);
                        (info.name, line)
                    })
                    .collect();
                let index = match_adapter(name, &described)?;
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

    /// Compiles WGSL source into a compute pipeline for `entry_point`, with
    /// `overrides` setting the shader's `override` constants (e.g. workgroup
    /// size). On failure, returns the compiler's diagnostics instead of
    /// panicking in wgpu's default error handler.
    pub fn pipeline(
        &self,
        source: &str,
        entry_point: &str,
        overrides: &[(&str, f64)],
    ) -> Result<ComputePipeline> {
        let scope = self.device.push_error_scope(ErrorFilter::Validation);
        let module = self.device.create_shader_module(ShaderModuleDescriptor {
            label: Some(entry_point),
            source: ShaderSource::Wgsl(source.into()),
        });
        let pipeline = self
            .device
            .create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some(entry_point),
                layout: None, // derived from the shader's bindings
                module: &module,
                entry_point: Some(entry_point),
                compilation_options: PipelineCompilationOptions {
                    constants: overrides,
                    ..Default::default()
                },
                cache: None,
            });
        if let Some(err) = pollster::block_on(scope.pop()) {
            return Err(format!("building shader '{entry_point}' failed:\n{err}").into());
        }
        Ok(pipeline)
    }

    /// Runs `step` inside out-of-memory and validation error scopes, so a failed allocation (or
    /// a bad call) becomes an error naming `what` instead of a panic in wgpu's default handler.
    fn catch<T>(&self, what: &str, step: impl FnOnce() -> T) -> Result<T> {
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

    /// Creates a buffer, returning an error if the GPU or the host is out of memory.
    pub fn buffer(&self, descriptor: &BufferDescriptor) -> Result<Buffer> {
        let what = format!(
            "allocating the {} buffer of {} bytes",
            descriptor.label.unwrap_or("unnamed"),
            descriptor.size
        );
        self.catch(&what, || self.device.create_buffer(descriptor))
    }

    /// Zero-filled storage buffer of at least `bytes` bytes (WebGPU zeroes new
    /// buffers). The size is rounded up to a multiple of 4, as storage
    /// bindings require; fails if it exceeds the device's binding limit.
    pub fn storage(&self, bytes: u64) -> Result<Buffer> {
        let size = bytes.next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT);
        let limits = self.device.limits();
        let max = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        if size == 0 || size > max {
            return Err(format!("storage buffer of {size} bytes is outside 1..={max}").into());
        }
        self.buffer(&BufferDescriptor {
            label: Some("storage"),
            size,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Writes `data` at the start of `buffer`. A length that isn't a multiple
    /// of 4 gets a zero-padded 4-byte tail, as `write_buffer` requires. Fails
    /// if wgpu can't allocate its staging copy.
    pub fn upload(&self, buffer: &Buffer, data: &[u8]) -> Result<()> {
        let what = format!("uploading {} bytes to the GPU", data.len());
        self.catch(&what, || {
            let whole = data.len() / 4 * 4;
            if whole > 0 {
                self.queue.write_buffer(buffer, 0, &data[..whole]);
            }
            if whole < data.len() {
                let mut tail = [0u8; 4];
                tail[..data.len() - whole].copy_from_slice(&data[whole..]);
                self.queue.write_buffer(buffer, whole as u64, &tail);
            }
        })
    }

    /// Fills `buffer` with zeros.
    pub fn clear(&self, buffer: &Buffer) -> Result<()> {
        self.catch("clearing a GPU buffer", || {
            let mut encoder = self
                .device
                .create_command_encoder(&CommandEncoderDescriptor::default());
            encoder.clear_buffer(buffer, 0, None);
            self.queue.submit([encoder.finish()]);
        })
    }

    /// Blocking copy of the first `out.len()` bytes of `buffer` into `out`.
    pub fn read_into(&self, buffer: &Buffer, out: &mut [u8]) -> Result<()> {
        if out.is_empty() {
            return Ok(());
        }
        let size = (out.len() as u64).next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT);
        if size > buffer.size() {
            return Err(format!("read of {size} bytes exceeds buffer of {}", buffer.size()).into());
        }
        let staging = self.buffer(&BufferDescriptor {
            label: Some("readback"),
            size,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })?;
        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, size);
        self.queue.submit([encoder.finish()]);

        let (sender, receiver) = mpsc::channel();
        staging.map_async(MapMode::Read, .., move |result| {
            // The receiver outlives the poll below, so the send can't fail.
            let _ = sender.send(result);
        });
        self.device.poll(PollType::wait_indefinitely())?;
        receiver.recv()??;
        out.copy_from_slice(&staging.get_mapped_range(..)?[..out.len()]);
        staging.unmap();
        Ok(())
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

    /// Runs `workgroups` workgroups of `pipeline` once, binding `buffers[i]` to
    /// `@group(0) @binding(i)`, waits for it, and returns its GPU execution
    /// time (wall-clock time of submit-to-completion if the device has no
    /// timestamp queries).
    ///
    /// Past the per-dimension limit (usually 65 535) the workgroups are spread
    /// over a 2D grid, so shaders must use the flat index
    /// `gid.x + gid.y * num_workgroups.x * WORKGROUP_SIZE` and guard it with
    /// `if (i < n)`: the grid may hold up to one row of extra workgroups.
    #[cfg(test)]
    pub fn dispatch(
        &self,
        pipeline: &ComputePipeline,
        buffers: &[&Buffer],
        workgroups: u32,
    ) -> Result<Duration> {
        let numbered: Vec<(u32, &Buffer)> = (0..).zip(buffers.iter().copied()).collect();
        self.dispatch_bindings(pipeline, &numbered, workgroups)
    }

    /// [`Gpu::dispatch`] with each buffer's `@binding` number given: for a pipeline whose entry
    /// point uses only some of the shader's bindings, which must be exactly the ones listed.
    pub fn dispatch_bindings(
        &self,
        pipeline: &ComputePipeline,
        buffers: &[(u32, &Buffer)],
        workgroups: u32,
    ) -> Result<Duration> {
        let max = self.device.limits().max_compute_workgroups_per_dimension;
        let x = workgroups.min(max);
        let y = workgroups.div_ceil(x);
        if y > max {
            return Err(
                format!("{workgroups} workgroups exceed the device limit of {max}²").into(),
            );
        }
        let scope = self.device.push_error_scope(ErrorFilter::Validation);

        let entries: Vec<BindGroupEntry> = buffers
            .iter()
            .map(|&(binding, buffer)| BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            })
            .collect();
        let bind_group = self.device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });

        let timer = self.timestamps.then(|| self.timer()).transpose()?;
        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: None,
                timestamp_writes: timer.as_ref().map(|timer| ComputePassTimestampWrites {
                    query_set: &timer.queries,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: Some(1),
                }),
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.dispatch_workgroups(x, y, 1);
        }
        if let Some(timer) = &timer {
            encoder.resolve_query_set(&timer.queries, 0..2, &timer.resolved, 0);
        }

        // Data queued with `write_buffer` is uploaded on the next submit;
        // flush that first so the wall-clock fallback times only the dispatch.
        self.queue.submit([]);
        self.device.poll(PollType::wait_indefinitely())?;

        let start = Instant::now();
        self.queue.submit([encoder.finish()]);
        self.device.poll(PollType::wait_indefinitely())?;
        let wall_clock = start.elapsed();

        if let Some(err) = pollster::block_on(scope.pop()) {
            return Err(format!("dispatch failed:\n{err}").into());
        }
        let Some(timer) = timer else {
            return Ok(wall_clock);
        };
        let ticks: Vec<u64> = self.read(&timer.resolved)?;
        let nanos =
            ticks[1].saturating_sub(ticks[0]) as f64 * self.queue.get_timestamp_period() as f64;
        Ok(Duration::from_nanos(nanos as u64))
    }

    /// Blocking copy of a whole device buffer back to the host.
    pub fn read<T: Pod>(&self, buffer: &Buffer) -> Result<Vec<T>> {
        let staging = self.buffer(&BufferDescriptor {
            label: Some("readback"),
            size: buffer.size(),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })?;
        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, buffer.size());
        self.queue.submit([encoder.finish()]);

        let (sender, receiver) = mpsc::channel();
        staging.map_async(MapMode::Read, .., move |result| {
            // The receiver outlives the poll below, so the send can't fail.
            let _ = sender.send(result);
        });
        self.device.poll(PollType::wait_indefinitely())?;
        receiver.recv()??;

        // `pod_collect_to_vec` copies, so it doesn't need the mapping to be
        // aligned for `T`.
        let out: Vec<T> = bytemuck::pod_collect_to_vec(&staging.get_mapped_range(..)?);
        staging.unmap();
        Ok(out)
    }

    /// One-line summary of the device, for logs.
    pub fn describe(&self) -> String {
        let timing = if self.timestamps {
            "timestamp queries"
        } else {
            "wall clock (no timestamp queries)"
        };
        format!("{}, timing: {timing}", describe_adapter(&self.info))
    }

    /// Query set with begin/end timestamps of one compute pass, and the
    /// buffer they are resolved into.
    fn timer(&self) -> Result<Timer> {
        Ok(Timer {
            queries: self.device.create_query_set(&QuerySetDescriptor {
                label: Some("pass timestamps"),
                ty: QueryType::Timestamp,
                count: 2,
            }),
            resolved: self.buffer(&BufferDescriptor {
                label: Some("resolved timestamps"),
                size: 2 * size_of::<u64>() as u64,
                usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })?,
        })
    }
}

struct Timer {
    queries: wgpu::QuerySet,
    resolved: Buffer,
}

/// Number of workgroups of `size` invocations needed to cover `n` invocations.
/// Shaders guard with `if (i < n)` for the padding in the last workgroup.
///
pub fn group_count(n: u32, size: u32) -> u32 {
    n.div_ceil(size)
}

/// Every adapter `instance` can use, in the order [`print_adapters`] numbers
/// them. Adapter selection uses the same list, so every listed adapter can be
/// picked by name.
fn adapters(instance: &Instance) -> Vec<Adapter> {
    pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()))
}

/// Picks the adapter for `--adapter NAME`. `adapters` holds each adapter's
/// name and its [`describe_adapter`] line. An adapter whose name equals `name`
/// wins; otherwise exactly one line must contain `name`. Both comparisons
/// ignore case. Refuses with the candidate lines rather than guessing.
fn match_adapter(name: &str, adapters: &[(String, String)]) -> Result<usize> {
    if adapters.is_empty() {
        return Err("no WebGPU adapter found".into());
    }
    let wanted = name.to_lowercase();
    let exact: Vec<usize> = (0..adapters.len())
        .filter(|&i| adapters[i].0.to_lowercase() == wanted)
        .collect();
    if let [index] = exact.as_slice() {
        return Ok(*index);
    }
    let matches: Vec<usize> = (0..adapters.len())
        .filter(|&i| adapters[i].1.to_lowercase().contains(&wanted))
        .collect();
    let list = |indices: &[usize]| -> String {
        let mut text = String::new();
        for &i in indices {
            text.push_str("\n  ");
            text.push_str(&adapters[i].1);
        }
        text
    };
    match matches.as_slice() {
        [index] => Ok(*index),
        [] => {
            let all: Vec<usize> = (0..adapters.len()).collect();
            Err(format!(
                "no adapter matches \"{name}\"; the adapters are:{}",
                list(&all)
            )
            .into())
        }
        several => Err(format!(
            "\"{name}\" matches {} adapters; give more of the name:{}",
            several.len(),
            list(several)
        )
        .into()),
    }
}

/// Prints every adapter wgpu can see; handy for checking the driver setup.
pub fn print_adapters() -> Result<()> {
    let instance = Instance::new(InstanceDescriptor::new_without_display_handle_from_env());
    let adapters = adapters(&instance);
    if adapters.is_empty() {
        return Err("no WebGPU adapter found".into());
    }
    let defaults = Limits::default();
    for (i, adapter) in adapters.iter().enumerate() {
        let limits = adapter.limits();
        println!("Adapter {i}: {}", describe_adapter(&adapter.get_info()));
        println!(
            "  timestamp queries: {}",
            adapter.features().contains(Features::TIMESTAMP_QUERY)
        );
        println!(
            "  {:<40} {:>14} {:>14}",
            "limit", "this adapter", "WebGPU default"
        );
        #[rustfmt::skip]
        let rows: [(&str, u64, u64, Unit); 10] = [
            ("max_buffer_size", limits.max_buffer_size, defaults.max_buffer_size, Unit::Bytes),
            ("max_storage_buffer_binding_size", limits.max_storage_buffer_binding_size, defaults.max_storage_buffer_binding_size, Unit::Bytes),
            ("max_uniform_buffer_binding_size", limits.max_uniform_buffer_binding_size, defaults.max_uniform_buffer_binding_size, Unit::Bytes),
            ("max_storage_buffers_per_shader_stage", limits.max_storage_buffers_per_shader_stage.into(), defaults.max_storage_buffers_per_shader_stage.into(), Unit::Count),
            ("max_compute_workgroup_storage_size", limits.max_compute_workgroup_storage_size.into(), defaults.max_compute_workgroup_storage_size.into(), Unit::Bytes),
            ("max_compute_invocations_per_workgroup", limits.max_compute_invocations_per_workgroup.into(), defaults.max_compute_invocations_per_workgroup.into(), Unit::Count),
            ("max_compute_workgroup_size_x", limits.max_compute_workgroup_size_x.into(), defaults.max_compute_workgroup_size_x.into(), Unit::Count),
            ("max_compute_workgroups_per_dimension", limits.max_compute_workgroups_per_dimension.into(), defaults.max_compute_workgroups_per_dimension.into(), Unit::Count),
            ("min_storage_buffer_offset_alignment", limits.min_storage_buffer_offset_alignment.into(), defaults.min_storage_buffer_offset_alignment.into(), Unit::Bytes),
            ("max_bind_groups", limits.max_bind_groups.into(), defaults.max_bind_groups.into(), Unit::Count),
        ];
        for (name, value, default, unit) in rows {
            println!(
                "  {name:<40} {:>14} {:>14}",
                unit.format(value),
                unit.format(default)
            );
        }
    }
    Ok(())
}

/// How `print_adapters` shows a limit's value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    Bytes,
    Count,
}

impl Unit {
    fn format(self, value: u64) -> String {
        const KIB: u64 = 1024;
        const MIB: u64 = 1024 * KIB;
        const GIB: u64 = 1024 * MIB;
        match self {
            Unit::Count => value.to_string(),
            Unit::Bytes if value >= GIB => format!("{:.2} GiB", value as f64 / GIB as f64),
            Unit::Bytes if value >= MIB => format!("{:.0} MiB", value as f64 / MIB as f64),
            Unit::Bytes if value >= KIB => format!("{:.0} KiB", value as f64 / KIB as f64),
            Unit::Bytes => format!("{value} B"),
        }
    }
}

fn describe_adapter(info: &AdapterInfo) -> String {
    let driver = format!("{} {}", info.driver, info.driver_info);
    let driver = driver.trim();
    if driver.is_empty() {
        // Metal reports no driver strings.
        format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type)
    } else {
        format!(
            "{} ({:?}, {:?}, driver: {driver})",
            info.name, info.backend, info.device_type
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter_list() -> Vec<(String, String)> {
        [
            (
                "AMD Radeon Pro 555X",
                "AMD Radeon Pro 555X (Metal, DiscreteGpu)",
            ),
            (
                "Intel(R) UHD Graphics 630",
                "Intel(R) UHD Graphics 630 (Metal, IntegratedGpu)",
            ),
        ]
        .map(|(name, line)| (name.to_string(), line.to_string()))
        .to_vec()
    }

    #[test]
    fn matches_part_of_name() {
        assert_eq!(match_adapter("intel", &adapter_list()).unwrap(), 1);
    }

    #[test]
    fn matches_case_insensitively() {
        assert_eq!(match_adapter("rAdEoN", &adapter_list()).unwrap(), 0);
    }

    #[test]
    fn matches_backend_and_type_text() {
        assert_eq!(match_adapter("integrated", &adapter_list()).unwrap(), 1);
    }

    #[test]
    fn no_match_lists_adapters() {
        let err = match_adapter("nvidia", &adapter_list())
            .unwrap_err()
            .to_string();
        assert!(
            err.starts_with("no adapter matches \"nvidia\"; the adapters are:"),
            "{err}"
        );
        assert!(
            err.contains("\n  AMD Radeon Pro 555X (Metal, DiscreteGpu)"),
            "{err}"
        );
        assert!(
            err.contains("\n  Intel(R) UHD Graphics 630 (Metal, IntegratedGpu)"),
            "{err}"
        );
    }

    #[test]
    fn several_matches_refused() {
        let err = match_adapter("metal", &adapter_list())
            .unwrap_err()
            .to_string();
        assert!(
            err.starts_with("\"metal\" matches 2 adapters; give more of the name:"),
            "{err}"
        );
        assert!(
            err.contains("\n  AMD Radeon Pro 555X (Metal, DiscreteGpu)"),
            "{err}"
        );
    }

    #[test]
    fn ambiguous_identical_lines() {
        let twins = vec![adapter_list()[0].clone(), adapter_list()[0].clone()];
        let err = match_adapter("amd", &twins).unwrap_err().to_string();
        assert!(err.contains("matches 2 adapters"), "{err}");
    }

    #[test]
    fn exact_name_wins_over_substring() {
        let list = vec![
            ("GPU".to_string(), "GPU (Vulkan, Cpu)".to_string()),
            (
                "GPU Pro".to_string(),
                "GPU Pro (Vulkan, DiscreteGpu)".to_string(),
            ),
        ];
        assert_eq!(match_adapter("gpu", &list).unwrap(), 0);
    }

    #[test]
    fn no_adapters() {
        let err = match_adapter("x", &[]).unwrap_err().to_string();
        assert_eq!(err, "no WebGPU adapter found");
    }

    #[test]
    fn failed_buffer_creation_is_an_error_not_a_panic() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let too_big = gpu.device.limits().max_buffer_size + 4;
        let err = gpu
            .buffer(&BufferDescriptor {
                label: Some("too big"),
                size: too_big,
                usage: BufferUsages::STORAGE,
                mapped_at_creation: false,
            })
            .expect_err("a buffer over max_buffer_size must fail");
        let text = err.to_string();
        assert!(text.contains("too big"), "{text}");
    }
}
