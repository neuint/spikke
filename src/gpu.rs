//! Thin layer over `wgpu` (WebGPU) that every sample shares: adapter and
//! device selection, compute pipeline creation with readable shader errors,
//! buffer helpers, and GPU-side timing of a dispatch.
//!
//! wgpu's API is asynchronous; this is a CLI, so every future is driven to
//! completion on the spot with `pollster::block_on`.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use bytemuck::Pod;
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{
    Adapter, AdapterInfo, BindGroupDescriptor, BindGroupEntry, Buffer, BufferDescriptor,
    BufferUsages, CommandEncoderDescriptor, ComputePassDescriptor, ComputePassTimestampWrites,
    ComputePipeline, ComputePipelineDescriptor, Device, DeviceDescriptor, ErrorFilter, Features,
    Instance, InstanceDescriptor, Limits, MapMode, PipelineCompilationOptions, PollType,
    PowerPreference, QuerySetDescriptor, QueryType, Queue, RequestAdapterOptions,
    ShaderModuleDescriptor, ShaderSource,
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Workgroup counts for one dispatch, per dimension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Workgroups {
    pub x: u32,
    pub y: u32,
}

/// One WebGPU device with its queue, and whether it can time dispatches with
/// timestamp queries.
pub struct Gpu {
    pub device: Device,
    pub queue: Queue,
    info: AdapterInfo,
    timestamps: bool,
}

impl Gpu {
    /// Picks the high-performance adapter (usually the discrete or only GPU),
    /// which may also be a software adapter on machines without one. Set
    /// `WGPU_BACKEND` (e.g. `vulkan`, `metal`, `dx12`) to force a backend.
    pub fn try_new() -> Result<Self> {
        let instance = Instance::new(InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            power_preference: PowerPreference::HighPerformance,
            ..Default::default()
        }))?;

        // Timestamp queries are optional in WebGPU; fall back to wall-clock
        // timing when the adapter lacks them.
        let timestamps = adapter.features().contains(Features::TIMESTAMP_QUERY);
        let required_features = if timestamps {
            Features::TIMESTAMP_QUERY
        } else {
            Features::empty()
        };
        // Default limits: what every WebGPU implementation guarantees, so the
        // samples run anywhere (e.g. 256 invocations per workgroup).
        let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
            label: Some("spikke"),
            required_features,
            required_limits: Limits::default(),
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

    /// Storage buffer initialised with a copy of `data`. Whether a shader may
    /// write it is declared in WGSL (`var<storage, read>` or `read_write`).
    pub fn storage_from<T: Pod>(&self, data: &[T]) -> Buffer {
        self.device.create_buffer_init(&BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(data),
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        })
    }

    /// Zero-filled storage buffer of `len` elements (WebGPU zeroes new buffers).
    pub fn storage<T: Pod>(&self, len: usize) -> Buffer {
        self.device.create_buffer(&BufferDescriptor {
            label: None,
            size: (len * size_of::<T>()) as u64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        })
    }

    /// Uniform buffer holding `params`, a `#[repr(C)]` struct matching the
    /// shader's `var<uniform>` struct field for field.
    pub fn uniform<T: Pod>(&self, params: &T) -> Buffer {
        self.device.create_buffer_init(&BufferInitDescriptor {
            label: None,
            contents: bytemuck::bytes_of(params),
            usage: BufferUsages::UNIFORM,
        })
    }

    /// Runs `pipeline` once, binding `buffers[i]` to `@group(0) @binding(i)`,
    /// waits for it, and returns its GPU execution time (wall-clock time of
    /// submit-to-completion if the device has no timestamp queries).
    pub fn dispatch(
        &self,
        pipeline: &ComputePipeline,
        buffers: &[&Buffer],
        workgroups: Workgroups,
    ) -> Result<Duration> {
        let scope = self.device.push_error_scope(ErrorFilter::Validation);

        let entries: Vec<BindGroupEntry> = buffers
            .iter()
            .enumerate()
            .map(|(i, buffer)| BindGroupEntry {
                binding: i as u32,
                resource: buffer.as_entire_binding(),
            })
            .collect();
        let bind_group = self.device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });

        let timer = self.timestamps.then(|| self.timer());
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
            pass.dispatch_workgroups(workgroups.x, workgroups.y, 1);
        }
        if let Some(timer) = &timer {
            encoder.resolve_query_set(&timer.queries, 0..2, &timer.resolved, 0);
        }

        // Buffers made with `create_buffer_init` are uploaded on the next
        // submit; flush that first so the wall-clock fallback times only the
        // dispatch.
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
        let staging = self.device.create_buffer(&BufferDescriptor {
            label: Some("readback"),
            size: buffer.size(),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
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
    fn timer(&self) -> Timer {
        Timer {
            queries: self.device.create_query_set(&QuerySetDescriptor {
                label: Some("pass timestamps"),
                ty: QueryType::Timestamp,
                count: 2,
            }),
            resolved: self.device.create_buffer(&BufferDescriptor {
                label: Some("resolved timestamps"),
                size: 2 * size_of::<u64>() as u64,
                usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
        }
    }
}

struct Timer {
    queries: wgpu::QuerySet,
    resolved: Buffer,
}

/// Number of workgroups of `size` invocations needed to cover `n` items.
/// Shaders guard with `if (i < n)` for the padding in the last workgroup.
///
/// # Panics
///
/// If the count doesn't fit in `u32`; dispatch limits are far lower anyway.
pub fn group_count(n: usize, size: usize) -> u32 {
    let count = n.div_ceil(size);
    u32::try_from(count).unwrap_or_else(|_| panic!("{count} workgroups don't fit in u32"))
}

/// Prints every adapter wgpu can see; handy for checking the driver setup.
pub fn print_adapters() -> Result<()> {
    let instance = Instance::new(InstanceDescriptor::new_without_display_handle_from_env());
    let adapters: Vec<Adapter> =
        pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
    if adapters.is_empty() {
        return Err("no WebGPU adapter found".into());
    }
    for (i, adapter) in adapters.iter().enumerate() {
        let limits = adapter.limits();
        println!("Adapter {i}: {}", describe_adapter(&adapter.get_info()));
        println!(
            "  max workgroup invocations {}, max storage binding {} MiB, timestamp queries: {}",
            limits.max_compute_invocations_per_workgroup,
            limits.max_storage_buffer_binding_size / (1024 * 1024),
            adapter.features().contains(Features::TIMESTAMP_QUERY),
        );
    }
    Ok(())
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
