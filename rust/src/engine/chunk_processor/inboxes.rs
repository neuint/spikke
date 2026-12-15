//! The inboxes of the whole file: delivering what other shards sent, sealing the digest, and
//! reading and setting them.

use bytemuck::Zeroable;

use crate::domain::digest;
use crate::engine::chunk_processor::params::{INCOMING_CAPACITY, Incoming, Params, WORKGROUP_SIZE};
use crate::engine::chunk_processor::processor::ChunkProcessor;
use crate::platform::error::Result;
use crate::platform::gpu;

impl<'gpu> ChunkProcessor<'gpu> {
    /// Adds signals from other shards to what the nodes read in the next tick. Call it before
    /// [`ChunkProcessor::end_tick`] of the tick they were sent in.
    pub fn deliver(&mut self, signals: &[Incoming]) -> Result<()> {
        for batch in signals.chunks(INCOMING_CAPACITY) {
            self.gpu
                .upload(&self.incoming, bytemuck::cast_slice(batch))?;
            let params = Params {
                shard_nodes: self.shape.nodes as u32,
                incoming_count: batch.len() as u32,
                ..Params::zeroed()
            };
            self.gpu
                .queue
                .write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
            self.gpu_time += self.gpu.dispatch_bindings(
                &self.deliver,
                &[
                    (2, &self.params),
                    (6, &self.next_inbox),
                    (9, &self.incoming),
                ],
                gpu::group_count(batch.len() as u32, WORKGROUP_SIZE),
            )?;
        }
        Ok(())
    }

    /// The digest words of the tick that every chunk has just run: the blocks of the node
    /// records as the tick left them, then the blocks of what the file's own edges sent, then
    /// the blocks of the edge records as the tick left them (see `domain/digest.rs`). Call it
    /// once per tick, after the last chunk and before [`ChunkProcessor::deliver`].
    pub fn seal(&mut self) -> Result<Vec<u32>> {
        let params = Params {
            shard_nodes: self.shape.nodes as u32,
            ..Params::zeroed()
        };
        self.gpu
            .queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        self.gpu_time += self.gpu.dispatch_bindings(
            &self.seal,
            &[(2, &self.params), (6, &self.next_inbox), (10, &self.digest)],
            gpu::group_count(self.shape.nodes as u32, WORKGROUP_SIZE),
        )?;
        let mut bytes = vec![0u8; digest::buffer_bytes(self.shape.nodes) as usize];
        self.gpu.read_into(&self.digest, &mut bytes)?;
        Ok(bytemuck::pod_collect_to_vec(&bytes))
    }

    /// Copies what the nodes were sent in the running tick so far into `inboxes`, sized as the
    /// file's inbox section.
    pub fn read_next_inboxes(&self, inboxes: &mut [u8]) -> Result<()> {
        if inboxes.len() as u64 != self.shape.inbox_section_bytes() {
            return Err(format!("{} bytes can't hold the inboxes", inboxes.len()).into());
        }
        self.gpu.read_into(&self.next_inbox, inboxes)
    }

    /// Replaces what the nodes were sent in the running tick: a result taken from another
    /// replica in place of this one's own.
    pub fn set_next_inboxes(&self, inboxes: &[u8]) -> Result<()> {
        if inboxes.len() as u64 != self.shape.inbox_section_bytes() {
            return Err(format!("{} bytes aren't the inboxes", inboxes.len()).into());
        }
        self.gpu.upload(&self.next_inbox, inboxes)
    }

    /// Sets what the nodes read in the next tick: the file's inbox section.
    pub fn set_inboxes(&self, inboxes: &[u8]) -> Result<()> {
        if inboxes.len() as u64 != self.shape.inbox_section_bytes() {
            return Err(format!(
                "{} inbox bytes for {} nodes × {} channels",
                inboxes.len(),
                self.shape.nodes,
                self.shape.channels
            )
            .into());
        }
        self.gpu.upload(&self.inbox, inboxes)
    }

    /// Copies what the nodes read in the next tick into `inboxes`, sized as the file's inbox
    /// section.
    pub fn read_inboxes(&self, inboxes: &mut [u8]) -> Result<()> {
        if inboxes.len() as u64 != self.shape.inbox_section_bytes() {
            return Err(format!("{} bytes can't hold the inboxes", inboxes.len()).into());
        }
        self.gpu.read_into(&self.inbox, inboxes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::synapse_target::SynapseTargets;
    use crate::engine::chunk_processor::testing::{self, NODE, NODES};
    use crate::platform::gpu::Gpu;

    #[test]
    fn inboxes_set_by_the_host_are_read_in_the_next_tick() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let (mut nodes, mut edges, _) = testing::run(&gpu, NODES, 0);
        let empty = SynapseTargets::new(testing::shape());
        let mut processor = ChunkProcessor::try_new(
            &gpu,
            testing::shape(),
            NODES as u64,
            testing::views(NODES as u64),
            &testing::model(),
            7,
        )
        .expect("processor");
        let mut inboxes = vec![0u8; NODES * 8];
        for (n, inbox) in inboxes.chunks_exact_mut(8).enumerate() {
            inbox[..4].copy_from_slice(&(n as i32 - 500).to_le_bytes());
            inbox[4..].copy_from_slice(&(-(n as i32)).to_le_bytes());
        }
        processor.set_inboxes(&inboxes).expect("set");
        processor
            .tick_chunk(0, &mut nodes, &mut edges, &empty)
            .expect("tick");
        for (n, record) in nodes.chunks_exact(NODE).enumerate() {
            let info = &record[1..];
            assert_eq!(
                testing::i32_at(info, 0),
                n as i32 - 500,
                "channel 0 of node {n}"
            );
            assert_eq!(
                testing::i32_at(info, 4),
                -(n as i32),
                "channel 1 of node {n}"
            );
            assert_eq!(testing::i32_at(info, 12), 7, "tick of node {n}");
        }
    }
}
