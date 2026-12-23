//! The inboxes of the whole file: delivering what other shards sent, sealing the digest, and
//! reading and setting them.

use bytemuck::Zeroable;

use crate::domain::digest;
use crate::engine::chunk_processor::params::{INCOMING_CAPACITY, Incoming, Params, WORKGROUP_SIZE};
use crate::engine::chunk_processor::processor::ChunkProcessor;
use crate::platform::error::Result;
use crate::platform::gpu;

/// One of the two inbox buffers of the whole file.
#[derive(Clone, Copy)]
enum Inbox {
    /// What the nodes read in the tick about to run, or running.
    Read,
    /// What they are sent in it, and read in the next.
    Next,
}

impl<'gpu> ChunkProcessor<'gpu> {
    /// Adds signals from other shards to what the nodes read in the next tick. Call it before
    /// [`ChunkProcessor::end_tick`] of the tick they were sent in.
    pub fn deliver(&mut self, signals: &[Incoming]) -> Result<()> {
        self.add_to_inboxes(signals, Inbox::Next)
    }

    /// Adds signals from outside to what the nodes read in the tick about to run. Call it
    /// before the tick's first chunk: nothing of it is left when the tick has ended.
    pub fn deliver_before_tick(&mut self, signals: &[Incoming]) -> Result<()> {
        self.add_to_inboxes(signals, Inbox::Read)
    }

    /// Adds `signals` to the inbox values of `inbox`, a batch at a time.
    fn add_to_inboxes(&mut self, signals: &[Incoming], inbox: Inbox) -> Result<()> {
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
            let inboxes = match inbox {
                Inbox::Read => &self.inbox,
                Inbox::Next => &self.next_inbox,
            };
            self.gpu_time += self.gpu.dispatch_bindings(
                &self.deliver,
                &[(2, &self.params), (6, inboxes), (9, &self.incoming)],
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

    use crate::domain::edge_target::EdgeTargets;
    use crate::engine::chunk_processor::testing::{self, NODE, NODES};
    use crate::platform::gpu::Gpu;

    #[test]
    fn inboxes_set_by_the_host_are_read_in_the_next_tick() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let (mut nodes, mut edges, _) = testing::run(&gpu, NODES, 0);
        let empty = EdgeTargets::new(testing::shape());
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

    #[test]
    fn signals_delivered_before_a_tick_are_read_by_it() {
        let gpu = Gpu::try_new(None).expect("GPU adapter");
        let (mut nodes, mut edges, _) = testing::run(&gpu, NODES, 0);
        let empty = EdgeTargets::new(testing::shape());
        let mut processor = ChunkProcessor::try_new(
            &gpu,
            testing::shape(),
            NODES as u64,
            testing::views(NODES as u64),
            &testing::model(),
            7,
        )
        .expect("processor");
        // Node 5 was already sent 100 on channel 0, as a file's inboxes hold it.
        let mut inboxes = vec![0u8; NODES * 8];
        inboxes[5 * 8..5 * 8 + 4].copy_from_slice(&100i32.to_le_bytes());
        processor.set_inboxes(&inboxes).expect("set");
        let signal = |node: u32, channel: u32, amount: i32| Incoming {
            node,
            channel,
            amount,
        };
        processor
            .deliver_before_tick(&[
                signal(5, 0, 7),
                signal(5, 1, -3),
                signal(1000, 1, 9),
                signal(5, 0, 2),
            ])
            .expect("deliver");
        processor
            .tick_chunk(0, &mut nodes, &mut edges, &empty)
            .expect("tick");
        let read = |node: usize, channel: usize| {
            testing::i32_at(&nodes[node * NODE + 1..(node + 1) * NODE], channel * 4)
        };
        assert_eq!(read(5, 0), 109, "added to what node 5 was sent before");
        assert_eq!(read(5, 1), -3);
        assert_eq!(read(1000, 1), 9);
        assert_eq!(
            (read(6, 0), read(6, 1)),
            (0, 0),
            "a node nothing was sent to"
        );
    }
}
