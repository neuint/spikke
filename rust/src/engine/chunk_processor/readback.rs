//! Reading a chunk's records and outputs back from the GPU.

use crate::domain::format::NODE_BYTES;
use crate::engine::chunk_processor::params::OUTPUT_BYTES;
use crate::engine::chunk_processor::processor::ChunkProcessor;
use crate::platform::error::Result;

impl<'gpu> ChunkProcessor<'gpu> {
    /// Copies the edge records of the uploaded chunk back into `edges`: what the ticks since the
    /// upload made of them. A run needs none: every tick copies back the records it changed.
    #[cfg(test)]
    pub fn read_edges(&self, edges: &mut [u8]) -> Result<()> {
        let chunk = self.loaded.ok_or("no chunk was uploaded before the read")?;
        let bytes = chunk.count * self.shape.edges_per_node * self.shape.edge_bytes();
        if edges.len() as u64 != bytes {
            return Err(format!(
                "{} bytes can't hold the edges of the {} nodes on the GPU",
                edges.len(),
                chunk.count
            )
            .into());
        }
        self.gpu.read_into(&self.edges, edges)
    }

    /// Copies the node records of the uploaded chunk back into `nodes`. The edge records a tick
    /// changes come back with the tick itself: see [`ChunkProcessor::run_tick`].
    pub fn read_nodes(&self, nodes: &mut [u8]) -> Result<()> {
        let chunk = self.loaded.ok_or("no chunk was uploaded before the read")?;
        if nodes.len() as u64 != chunk.count * NODE_BYTES {
            return Err(format!(
                "{} bytes can't hold the {} nodes on the GPU",
                nodes.len(),
                chunk.count
            )
            .into());
        }
        self.gpu.read_into(&self.nodes, nodes)
    }

    /// Copies the outputs of the uploaded chunk's nodes in the tick it last ran into `outputs`,
    /// [`OUTPUT_BYTES`] each: what the model's `neuron` returned, 0 for "sent nothing".
    pub fn read_outputs(&self, outputs: &mut [u8]) -> Result<()> {
        let chunk = self.loaded.ok_or("no chunk was uploaded before the read")?;
        if outputs.len() as u64 != chunk.count * OUTPUT_BYTES {
            return Err(format!(
                "{} bytes can't hold the outputs of the {} nodes on the GPU",
                outputs.len(),
                chunk.count
            )
            .into());
        }
        self.gpu.read_into(&self.outputs, outputs)
    }
}

#[cfg(test)]
mod tests {

    use crate::platform::gpu::Gpu;

    #[test]
    fn upload_and_read_pad_odd_lengths() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let buffer = gpu.storage(16).expect("buffer");
        let data: Vec<u8> = (1..=14).collect();
        gpu.upload(&buffer, &data).expect("upload");
        let mut out = vec![0u8; 14];
        gpu.read_into(&buffer, &mut out).expect("read");
        assert_eq!(out, data);
    }
}
