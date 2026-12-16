//! What a dispatch leaves for the host: signals to other shards, the edits and the connects
//! its neurons asked for, and the destinations its synapses moved to.

use std::mem;

use crate::domain::edit::{self, Edit};
use crate::domain::synapse_target::{self, Connect, OwnMove};
use crate::engine::chunk_processor::params::Sent;
use crate::engine::chunk_processor::processor::ChunkProcessor;
use crate::platform::error::Result;

/// Words of one outbox record in a space that uses `dimensions` dimensions: a word per
/// coordinate, the channel and the amount. `OUTBOX_RECORD_SIZE` in `shaders/core/constants.wesl`.
pub(super) fn outbox_record_words(dimensions: usize) -> usize {
    dimensions + 2
}

impl<'gpu> ChunkProcessor<'gpu> {
    /// Moves what the last dispatch sent to other shards from the GPU to `sent`, and empties
    /// the outbox for the next one.
    pub(super) fn drain_outbox(&mut self) -> Result<()> {
        if self.outbox_capacity == 0 {
            return Ok(());
        }
        let mut count = [0u8; 4];
        self.gpu.read_into(&self.outbox, &mut count)?;
        let count = u32::from_le_bytes(count);
        if count == 0 {
            return Ok(());
        }
        if count > self.outbox_capacity {
            return Err(format!(
                "the GPU sent {count} signals to other shards from a chunk with {} edges",
                self.outbox_capacity
            )
            .into());
        }
        let used = self.shape.dimensions.count() as usize;
        let record_words = outbox_record_words(used);
        let words = 1 + count as usize * record_words;
        let mut bytes = vec![0u8; words * size_of::<u32>()];
        self.gpu.read_into(&self.outbox, &mut bytes)?;
        let words: Vec<u32> = bytemuck::pod_collect_to_vec(&bytes);
        for record in words[1..].chunks_exact(record_words) {
            let (position, signal) = record.split_at(used);
            let to = self.shape.dimensions.index_of(position).ok_or_else(|| {
                format!("an edge leads to {position:?}, which is outside the space")
            })?;
            self.sent.push(Sent {
                to,
                channel: signal[0],
                amount: signal[1] as i32,
            });
        }
        self.gpu.upload(&self.outbox, &[0u8; 4])
    }

    /// What the current tick sent to nodes of other shards so far, in no particular order;
    /// the list starts again empty.
    pub fn take_sent(&mut self) -> Vec<Sent> {
        mem::take(&mut self.sent)
    }

    /// Moves the edits the last dispatch asked for from the GPU to `edits`, and empties the edit
    /// outbox for the next one.
    pub(super) fn drain_edits(&mut self) -> Result<()> {
        if self.edit_capacity == 0 {
            return Ok(());
        }
        let mut count = [0u8; 4];
        self.gpu.read_into(&self.edit_outbox, &mut count)?;
        let count = u32::from_le_bytes(count);
        if count == 0 {
            return Ok(());
        }
        if count > self.edit_capacity {
            return Err(format!(
                "the GPU asked for {count} edits from a chunk with room for {}",
                self.edit_capacity
            )
            .into());
        }
        let dimensions = self.shape.dimensions;
        let used = dimensions.count() as usize;
        let record_words = edit::record_words(used as u64) as usize;
        let words = 1 + count as usize * record_words;
        let mut bytes = vec![0u8; words * size_of::<u32>()];
        self.gpu.read_into(&self.edit_outbox, &mut bytes)?;
        let words: Vec<u32> = bytemuck::pod_collect_to_vec(&bytes);
        for record in words[1..].chunks_exact(record_words) {
            let (source, rest) = record.split_at(used);
            let (fields, rest) = rest.split_at(4);
            let (destination, asker) = rest.split_at(used);
            let [index, flags, low, high] = fields else {
                unreachable!("split at 4 words");
            };
            let info = (flags & 1 != 0).then(|| {
                let low = low.to_le_bytes();
                [low[0], low[1], low[2], low[3], *high as u8]
            });
            let destination = if flags & 2 == 0 {
                None
            } else {
                Some(dimensions.index_of(destination).ok_or_else(|| {
                    format!("an edit leads a synapse to {destination:?}, outside the space")
                })?)
            };
            self.edits.push(Edit {
                source: dimensions.index_of(source).unwrap_or(edit::OUTSIDE),
                index: *index,
                requester: self.shape.first_node + u64::from(asker[0]),
                k: asker[1],
                info,
                destination,
            });
        }
        self.gpu.upload(&self.edit_outbox, &[0u8; 4])
    }

    /// The edits of synapses the current tick asked for so far, in no particular order; the
    /// list starts again empty.
    pub fn take_edits(&mut self) -> Vec<Edit> {
        mem::take(&mut self.edits)
    }

    /// Moves the synapses the last dispatch asked to add from the GPU to `connects`, and empties
    /// the connect outbox for the next one.
    pub(super) fn drain_connects(&mut self) -> Result<()> {
        if self.connect_capacity == 0 {
            return Ok(());
        }
        let mut count = [0u8; 4];
        self.gpu.read_into(&self.connect_outbox, &mut count)?;
        let count = u32::from_le_bytes(count);
        if count == 0 {
            return Ok(());
        }
        if count > self.connect_capacity {
            return Err(format!(
                "the GPU asked for {count} synapses to add from a chunk with room for {}",
                self.connect_capacity
            )
            .into());
        }
        let dimensions = self.shape.dimensions;
        let used = dimensions.count();
        let record_words = synapse_target::connect_record_words(used) as usize;
        let words = 1 + count as usize * record_words;
        let mut bytes = vec![0u8; words * size_of::<u32>()];
        self.gpu.read_into(&self.connect_outbox, &mut bytes)?;
        let words: Vec<u32> = bytemuck::pod_collect_to_vec(&bytes);
        for record in words[1..].chunks_exact(record_words) {
            let (destination, asker) = record.split_at(used as usize);
            let to = dimensions.index_of(destination).ok_or_else(|| {
                format!("a neuron asked for a synapse to {destination:?}, outside the space")
            })?;
            let asker = u64::from(asker[0]);
            if asker >= self.shape.nodes {
                return Err(format!(
                    "the GPU says node {asker} of a file of {} asked for a synapse",
                    self.shape.nodes
                )
                .into());
            }
            self.connects.push(Connect {
                source: self.shape.first_node + asker,
                to,
            });
        }
        self.gpu.upload(&self.connect_outbox, &[0u8; 4])
    }

    /// The synapses the nodes of the current tick asked to add so far, in no particular order,
    /// indices in the space: from the node that asked to its destination. The list starts again
    /// empty.
    pub fn take_connects(&mut self) -> Vec<Connect> {
        mem::take(&mut self.connects)
    }

    /// The synapses of the file whose own results in the current tick so far lead elsewhere than
    /// they did, in no particular order: one move each, indices in the space. Found as the
    /// records a tick changed come back to the host's copy, from the "to" it held. The list
    /// starts again empty.
    pub fn take_destinations(&mut self) -> Vec<OwnMove> {
        mem::take(&mut self.moved)
    }
}

#[cfg(test)]
mod tests;
