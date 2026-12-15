//! The synapses a tick changed: gathered a batch at a time through the staging buffer, and
//! written back from the host.

use std::ops::Range;

use bytemuck::Zeroable;

use crate::domain::format::{self, EDGE_VERSION_BYTES};
use crate::domain::plan;
use crate::domain::synapse_target::OwnMove;
use crate::engine::chunk_processor::params::{Params, WORKGROUP_SIZE};
use crate::engine::chunk_processor::processor::{ChunkProcessor, Loaded};
use crate::platform::error::Result;
use crate::platform::gpu;

/// The entries `0..count` of the list of changed edges, in batches of at most `capacity`.
fn batches(count: u64, capacity: u64) -> impl Iterator<Item = Range<u64>> {
    (0..count.div_ceil(capacity)).map(move |k| k * capacity..((k + 1) * capacity).min(count))
}

impl<'gpu> ChunkProcessor<'gpu> {
    /// Copies the edge records the last `tick` dispatch wrote from the GPU into `edges`, the
    /// chunk's, and returns their indices in the chunk, in order. Only those records are read
    /// back, through the staging buffer a batch at a time.
    pub(super) fn gather_changed(&mut self, chunk: Loaded, edges: &mut [u8]) -> Result<Vec<u64>> {
        let mut count = [0u8; 4];
        self.gpu.read_into(&self.changed, &mut count)?;
        let count = u64::from(u32::from_le_bytes(count));
        if count == 0 {
            return Ok(Vec::new());
        }
        let chunk_edges = chunk.count * self.shape.edges_per_node;
        if count > chunk_edges {
            return Err(
                format!("the GPU changed {count} edges of a chunk with {chunk_edges}").into(),
            );
        }
        let mut list = vec![0u8; (1 + count) as usize * size_of::<u32>()];
        self.gpu.read_into(&self.changed, &mut list)?;
        let list: Vec<u32> = bytemuck::pod_collect_to_vec(&list);
        let record_bytes = self.shape.edge_bytes();
        let record = record_bytes as usize;
        let stride = (plan::staging_record_words(self.shape) * 4) as usize;
        let dimensions = self.shape.dimensions;
        let to =
            EDGE_VERSION_BYTES as usize..(EDGE_VERSION_BYTES + dimensions.edge_to_bytes()) as usize;
        let edges_per_node = self.shape.edges_per_node;
        // The chunk's first synapse, counted in the file.
        let first_synapse = chunk.first_node * edges_per_node;
        let mut packed: Vec<u8> = Vec::new();
        let mut changed: Vec<u64> = Vec::with_capacity(count as usize);
        for batch in batches(count, self.packed_records) {
            let params = Params {
                dimension_count: self.shape.dimensions.count() as u32,
                changed_first: batch.start as u32,
                changed_count: (batch.end - batch.start) as u32,
                ..Params::zeroed()
            };
            self.gpu
                .queue
                .write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
            self.gpu_time += self.gpu.dispatch_bindings(
                &self.gather,
                &[
                    (1, &self.edges),
                    (2, &self.params),
                    (13, &self.changed),
                    (14, &self.packed),
                ],
                gpu::group_count(params.changed_count, WORKGROUP_SIZE),
            )?;
            packed.resize((batch.end - batch.start) as usize * stride, 0);
            self.gpu.read_into(&self.packed, &mut packed)?;
            let entries = &list[1 + batch.start as usize..1 + batch.end as usize];
            for (&edge, bytes) in entries.iter().zip(packed.chunks_exact(stride)) {
                let edge = u64::from(edge);
                if edge >= chunk_edges {
                    return Err(format!(
                        "the GPU changed edge {edge} of a chunk with {chunk_edges}"
                    )
                    .into());
                }
                let at = (edge * record_bytes) as usize;
                let old = &edges[at..at + record];
                // Before the host's copy is overwritten: where the synapse led until now.
                if old[to.clone()] != bytes[to.clone()] {
                    let position = format::decode_position(&bytes[to.clone()]);
                    let destination = dimensions.index_of(&position).ok_or_else(|| {
                        format!("a synapse moved to {position:?}, outside the space")
                    })?;
                    // The synapse's index in the space: the file's are those of its nodes.
                    let synapse = self.shape.first_node * edges_per_node + first_synapse + edge;
                    self.moved.push(OwnMove {
                        synapse,
                        destination,
                    });
                }
                edges[at..at + record].copy_from_slice(&bytes[..record]);
                changed.push(edge);
            }
        }
        changed.sort_unstable();
        Ok(changed)
    }

    /// Makes the staging buffer hold only `records` records, so that a test can make a tick
    /// change more than one batch holds.
    #[cfg(test)]
    fn limit_staging(&mut self, records: u64) {
        assert!(
            (1..=self.packed_records).contains(&records),
            "the staging buffer holds {} records, not {records}",
            self.packed_records
        );
        self.packed_records = records;
    }

    /// Puts the edge records `records` (their indices in the uploaded chunk, in order) of the
    /// host's copy of the chunk's edges, `edges`, on the GPU: for a chunk that stays there from
    /// one tick to the next, once the host changed them. The words that cover them are uploaded
    /// whole, so the host's copy must be the GPU's in every other byte of them.
    pub fn write_edges(&self, edges: &[u8], records: &[u64]) -> Result<()> {
        let chunk = self
            .loaded
            .ok_or("no chunk was uploaded before the write")?;
        // Only neighbours in the list have their words joined: out of order, a word two records
        // share would be uploaded twice, and words would be uploaded that cover no record.
        debug_assert!(
            records.is_sorted(),
            "write_edges takes records in order, not {records:?}"
        );
        let chunk_edges = chunk.count * self.shape.edges_per_node;
        let record = self.shape.edge_bytes();
        if edges.len() as u64 != chunk_edges * record {
            return Err(format!(
                "{} bytes aren't the edges of the {} nodes on the GPU",
                edges.len(),
                chunk.count
            )
            .into());
        }
        // The words of the records, those of neighbouring records together.
        let mut words: Vec<Range<u64>> = Vec::new();
        for &edge in records {
            if edge >= chunk_edges {
                return Err(
                    format!("edge {edge} isn't one of the {chunk_edges} on the GPU").into(),
                );
            }
            let covered = edge * record / 4..((edge + 1) * record).div_ceil(4);
            match words.last_mut() {
                Some(last) if last.end >= covered.start => last.end = last.end.max(covered.end),
                _ => words.push(covered),
            }
        }
        for range in words {
            let start = range.start * 4;
            let end = (range.end * 4).min(edges.len() as u64);
            self.gpu
                .upload_at(&self.edges, start, &edges[start as usize..end as usize])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
