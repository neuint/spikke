//! Compute pipelines and timed dispatches of their workgroups.

use std::time::{Duration, Instant};

use wgpu::{
    BindGroupDescriptor, BindGroupEntry, Buffer, BufferDescriptor, BufferUsages,
    CommandEncoderDescriptor, ComputePassDescriptor, ComputePassTimestampWrites, ComputePipeline,
    ComputePipelineDescriptor, ErrorFilter, PipelineCompilationOptions, PollType,
    QuerySetDescriptor, QueryType, ShaderModuleDescriptor, ShaderSource,
};

use crate::platform::error::Result;
use crate::platform::gpu::device::Gpu;

impl Gpu {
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
