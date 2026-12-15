//! Buffers: creating them, uploading to them and reading them back.

use std::sync::mpsc;

use bytemuck::Pod;
use wgpu::{Buffer, BufferDescriptor, BufferUsages, CommandEncoderDescriptor, MapMode, PollType};

use crate::platform::error::Result;
use crate::platform::gpu::device::Gpu;

impl Gpu {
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
        self.upload_at(buffer, 0, data)
    }

    /// [`Gpu::upload`] at byte `offset` of `buffer`, a multiple of 4.
    pub fn upload_at(&self, buffer: &Buffer, offset: u64, data: &[u8]) -> Result<()> {
        if !offset.is_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT) {
            return Err(format!("an upload at byte {offset}, which isn't a whole word").into());
        }
        let what = format!("uploading {} bytes to the GPU", data.len());
        self.catch(&what, || {
            let whole = data.len() / 4 * 4;
            if whole > 0 {
                self.queue.write_buffer(buffer, offset, &data[..whole]);
            }
            if whole < data.len() {
                let mut tail = [0u8; 4];
                tail[..data.len() - whole].copy_from_slice(&data[whole..]);
                self.queue
                    .write_buffer(buffer, offset + whole as u64, &tail);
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
