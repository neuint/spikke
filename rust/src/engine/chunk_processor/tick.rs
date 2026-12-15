//! A tick of one chunk: upload, dispatch, the check that every node ran, and the end of a
//! tick, when the inboxes swap.

use std::mem;

use crate::domain::format::NODE_BYTES;
use crate::domain::synapse_target::SynapseTargets;
use crate::engine::chunk_processor::params::{PARAMS_BINDING, TICK_STORAGE_BUFFERS};
use crate::engine::chunk_processor::processor::{ChunkProcessor, Loaded};
use crate::platform::error::Result;

impl<'gpu> ChunkProcessor<'gpu> {
    /// Puts the records of the chunk `first_node..` on the GPU, for [`ChunkProcessor::run_tick`].
    pub fn upload(&mut self, first_node: u64, nodes: &[u8], edges: &[u8]) -> Result<()> {
        let count = self.check(first_node, nodes.len(), edges.len())?;
        self.loaded = None;
        self.gpu.upload(&self.nodes, nodes)?;
        self.gpu.upload(&self.edges, edges)?;
        self.loaded = Some(Loaded { first_node, count });
        Ok(())
    }

    /// Runs the current tick over the uploaded chunk: its nodes read their inboxes, and what
    /// they send is added to the next inboxes. `edges` is the host's copy of the chunk's edge
    /// records: the records the tick changed are copied into it, and their indices in the chunk
    /// returned, in order. Fails if the shader didn't reach every node of the chunk (it counts
    /// those it ran). Adds the dispatches' GPU time to [`ChunkProcessor::gpu_time`].
    pub fn run_tick(&mut self, edges: &mut [u8]) -> Result<Vec<u64>> {
        let chunk = self.loaded.ok_or("no chunk was uploaded before the tick")?;
        let edge_bytes = chunk.count * self.shape.edges_per_node * self.shape.edge_bytes();
        if edges.len() as u64 != edge_bytes {
            return Err(format!(
                "{} bytes aren't the edges of the {} nodes on the GPU",
                edges.len(),
                chunk.count
            )
            .into());
        }
        self.write_params(chunk)?;
        self.gpu.upload(&self.ran, &[0u8; 4])?;
        self.gpu.upload(&self.changed, &[0u8; 4])?;
        let bindings = [
            (0, &self.nodes),
            (1, &self.edges),
            (PARAMS_BINDING, &self.params),
            (3, &self.dimensions),
            (4, &self.first_position),
            (5, &self.inbox),
            (6, &self.next_inbox),
            (7, &self.shard_bounds),
            (8, &self.outbox),
            (10, &self.digest),
            (11, &self.outputs),
            (12, &self.ran),
            (13, &self.changed),
            (15, &self.edit_outbox),
            (16, &self.view),
            (17, &self.connect_outbox),
        ];
        debug_assert_eq!(
            bindings
                .iter()
                .filter(|(binding, _)| *binding != PARAMS_BINDING)
                .count(),
            TICK_STORAGE_BUFFERS as usize,
            "TICK_STORAGE_BUFFERS is checked against the GPU's limit: keep it the storage \
             buffers a tick binds"
        );
        self.gpu_time +=
            self.gpu
                .dispatch_bindings(&self.tick, &bindings, Self::group_count(chunk))?;
        let mut ran = [0u8; 4];
        self.gpu.read_into(&self.ran, &mut ran)?;
        let ran = u64::from(u32::from_le_bytes(ran));
        if ran != chunk.count {
            return Err(format!(
                "the GPU ran the tick for {ran} of the {} nodes of the chunk at node {}",
                chunk.count, chunk.first_node
            )
            .into());
        }
        self.drain_outbox()?;
        self.drain_edits()?;
        self.drain_connects()?;
        self.gather_changed(chunk, edges)
    }

    /// Runs the current tick over one chunk: uploads its records and the view of its lists in
    /// `targets`, the file's, dispatches, and reads the nodes back into `nodes` and the edge
    /// records the tick changed into `edges`. Returns the indices in the chunk of those edges, in
    /// order (see [`ChunkProcessor::run_tick`]).
    pub fn tick_chunk(
        &mut self,
        first_node: u64,
        nodes: &mut [u8],
        edges: &mut [u8],
        targets: &SynapseTargets,
    ) -> Result<Vec<u64>> {
        self.upload(first_node, nodes, edges)?;
        let count = nodes.len() as u64 / NODE_BYTES;
        self.set_view(&targets.view(first_node, count))?;
        let changed = self.run_tick(edges)?;
        self.read_nodes(nodes)?;
        Ok(changed)
    }

    /// Drops what the running tick did so far to the inboxes, the digest and the signals for
    /// other shards, so that it can run again from records the caller puts back.
    pub fn abandon_tick(&mut self) -> Result<()> {
        self.gpu.clear(&self.next_inbox)?;
        self.gpu.clear(&self.digest)?;
        self.sent.clear();
        self.edits.clear();
        self.connects.clear();
        self.moved.clear();
        Ok(())
    }

    /// Ends the tick, once every chunk has run it: what was sent becomes what the nodes read
    /// next, and the next inboxes start empty.
    pub fn end_tick(&mut self) -> Result<()> {
        mem::swap(&mut self.inbox, &mut self.next_inbox);
        self.gpu.clear(&self.next_inbox)?;
        self.gpu.clear(&self.digest)?;
        self.tick_number += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
