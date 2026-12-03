//! Thin layer over `opencl3` that every sample shares: device selection,
//! context + queue creation, program building with readable build logs, and
//! small buffer helpers.

use std::ptr;
use std::time::Duration;

use opencl3::command_queue::{CL_QUEUE_PROFILING_ENABLE, CommandQueue};
use opencl3::context::Context;
use opencl3::device::{CL_DEVICE_TYPE_ALL, CL_DEVICE_TYPE_GPU, Device};
use opencl3::event::Event;
use opencl3::memory::{Buffer, CL_MEM_COPY_HOST_PTR, CL_MEM_READ_ONLY, CL_MEM_READ_WRITE};
use opencl3::platform;
use opencl3::program::Program;
use opencl3::types::{CL_BLOCKING, cl_mem_flags};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// How kernels may use a buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    ReadOnly,
    ReadWrite,
}

/// One OpenCL device with its context and an in-order, profiling-enabled queue.
pub struct Gpu {
    pub device: Device,
    pub context: Context,
    pub queue: CommandQueue,
}

impl Gpu {
    /// Picks the first GPU found on any platform, falling back to any device
    /// (e.g. a CPU OpenCL driver) so the samples still run on CI machines.
    pub fn try_new() -> Result<Self> {
        let device = pick_device()?;
        let context = Context::from_device(&device)?;
        // `create_default` maps to clCreateCommandQueue (OpenCL 1.2), which is
        // what macOS provides.
        #[allow(deprecated)]
        let queue = CommandQueue::create_default(&context, CL_QUEUE_PROFILING_ENABLE)?;
        Ok(Self {
            device,
            context,
            queue,
        })
    }

    /// Compiles OpenCL C source. On failure, returns the compiler's build log
    /// instead of a bare error code.
    pub fn build_program(&self, source: &str, options: &str) -> Result<Program> {
        let mut program = Program::create_from_source(&self.context, source)?;
        if let Err(err) = program.build(&[self.device.id()], options) {
            let log = program.get_build_log(self.device.id()).unwrap_or_default();
            return Err(format!("OpenCL build failed ({err}):\n{log}").into());
        }
        Ok(program)
    }

    /// Device buffer initialised with a copy of `data`.
    pub fn buffer_from<T>(&self, data: &[T], access: Access) -> Result<Buffer<T>> {
        let access: cl_mem_flags = match access {
            Access::ReadOnly => CL_MEM_READ_ONLY,
            Access::ReadWrite => CL_MEM_READ_WRITE,
        };
        // SAFETY: with CL_MEM_COPY_HOST_PTR the driver copies `data` during the
        // call, so the pointer only has to be valid for `data.len()` elements now.
        let buffer = unsafe {
            Buffer::<T>::create(
                &self.context,
                access | CL_MEM_COPY_HOST_PTR,
                data.len(),
                data.as_ptr() as *mut _,
            )?
        };
        Ok(buffer)
    }

    /// Uninitialised device buffer of `len` elements.
    pub fn buffer<T>(&self, len: usize) -> Result<Buffer<T>> {
        // SAFETY: no host pointer is passed.
        let buffer =
            unsafe { Buffer::<T>::create(&self.context, CL_MEM_READ_WRITE, len, ptr::null_mut())? };
        Ok(buffer)
    }

    /// Blocking copy of a whole device buffer back to the host.
    pub fn read<T: Default + Clone>(&self, buffer: &Buffer<T>, len: usize) -> Result<Vec<T>> {
        let mut out = vec![T::default(); len];
        // SAFETY: blocking read into a host slice of exactly `len` elements.
        unsafe {
            self.queue
                .enqueue_read_buffer(buffer, CL_BLOCKING, 0, &mut out, &[])?
        };
        Ok(out)
    }

    /// One-line summary of the device, for logs.
    pub fn describe(&self) -> Result<String> {
        Ok(format!(
            "{} ({}) — {}, {} compute units, max work-group {}",
            self.device.name()?,
            self.device.vendor()?,
            self.device.version()?,
            self.device.max_compute_units()?,
            self.device.max_work_group_size()?,
        ))
    }
}

/// Device-side execution time of a finished kernel, from profiling counters.
pub fn kernel_time(event: &Event) -> Result<Duration> {
    event.wait()?;
    let start = event.profiling_command_start()?;
    let end = event.profiling_command_end()?;
    Ok(Duration::from_nanos(end.saturating_sub(start)))
}

/// Rounds `n` up to a multiple of `multiple` (global sizes must be a multiple
/// of the local size in OpenCL 1.2).
pub fn round_up(n: usize, multiple: usize) -> usize {
    n.div_ceil(multiple) * multiple
}

fn pick_device() -> Result<Device> {
    let platforms = platform::get_platforms()?;
    for kind in [CL_DEVICE_TYPE_GPU, CL_DEVICE_TYPE_ALL] {
        for platform in &platforms {
            if let Some(&id) = platform.get_devices(kind).unwrap_or_default().first() {
                return Ok(Device::new(id));
            }
        }
    }
    Err("no OpenCL device found".into())
}

/// Prints every platform and device; handy for checking the driver setup.
pub fn print_platforms() -> Result<()> {
    for (p, platform) in platform::get_platforms()?.iter().enumerate() {
        println!(
            "Platform {p}: {} ({})",
            platform.name()?,
            platform.version()?
        );
        for (d, id) in platform
            .get_devices(CL_DEVICE_TYPE_ALL)?
            .into_iter()
            .enumerate()
        {
            let device = Device::new(id);
            println!(
                "  Device {d}: {} — {} CUs, {} MiB global mem, max work-group {}",
                device.name()?,
                device.max_compute_units()?,
                device.global_mem_size()? / (1024 * 1024),
                device.max_work_group_size()?,
            );
        }
    }
    Ok(())
}
