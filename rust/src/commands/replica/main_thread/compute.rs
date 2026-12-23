//! Computing a tick, which ends with the vote for its result; again from the records before it
//! when no quorum agrees.

use std::ops::Range;
use std::time::Duration;

use crate::commands::replica::main_thread::replica_run::ReplicaRun;
use crate::commands::replica::timing::VIEW_WANTED_FOR;
use crate::domain::digest;
use crate::domain::events;
use crate::engine::barrier;
use crate::engine::chunk_processor::OUTPUT_BYTES;
use crate::engine::graph_file::Section;
use crate::engine::sections::{self, ChunkBytes, IO_SLICE_BYTES};
use crate::platform::error;
use crate::platform::pause;
use crate::platform::size;

impl ReplicaRun<'_> {
    /// The `file` tier: one chunk of the tick, read from the file and written back to it.
    fn tick_chunk_in_file(&mut self, chunk: &Range<u64>, bytes: &ChunkBytes) -> error::Result<()> {
        let mut nodes = vec![0u8; size::to_usize_range(&bytes.nodes).len()];
        let mut edges = vec![0u8; size::to_usize_range(&bytes.edges).len()];
        let sections = [
            (Section::Nodes, bytes.nodes.start, &mut nodes),
            (Section::Edges, bytes.edges.start, &mut edges),
        ];
        for (section, start, buf) in sections {
            let mut at = start;
            for slice in buf.chunks_mut(IO_SLICE_BYTES) {
                self.file.read_at(section, at, slice)?;
                at += slice.len() as u64;
            }
        }
        let changed =
            self.processor
                .tick_chunk(chunk.start, &mut nodes, &mut edges, &self.targets)?;
        // The nodes, and of the edges only those the tick changed.
        sections::mark_changed(&mut self.changes, 0, &changed);
        let mut at = bytes.nodes.start;
        for slice in nodes.chunks(IO_SLICE_BYTES) {
            self.file.write_at(Section::Nodes, at, slice)?;
            at += slice.len() as u64;
        }
        sections::write_changed_edges(&mut self.file, bytes.edges.start, &edges, &self.changes)?;
        self.changes.clear();
        Ok(())
    }

    /// Copies the records as they are before a tick, to compute it again from if no quorum
    /// agrees on it. Only in a run whose manifest sets `retries`.
    fn keep_before(&mut self) -> error::Result<()> {
        if self.resident {
            self.processor.read_nodes(&mut self.nodes)?;
        }
        let before = self.before.get_or_insert_default();
        before.nodes.clone_from(&self.nodes);
        before.edges.clone_from(&self.edges);
        Ok(())
    }

    /// Computes tick `tick` again, as attempt `attempt`, from the records as they were before
    /// it, and votes for the new result. `false` as [`ReplicaRun::compute`].
    pub(super) fn compute_again(&mut self, tick: u64, attempt: u32) -> error::Result<bool> {
        self.shared().tell(
            events::Kind::Warning,
            &format!(
                "WARNING: no quorum of shard {} agrees on tick {tick}: computing it again \
             (attempt {} of {})",
                self.shared().own.shard,
                attempt + 1,
                self.shared().manifest().retries + 1
            ),
        );
        let before = self
            .before
            .as_ref()
            .ok_or("the records before the tick weren't kept")?;
        // The edges the first attempt changed stay marked: the file gets them as they were.
        self.nodes.clone_from(&before.nodes);
        self.edges.clone_from(&before.edges);
        if self.resident {
            self.processor.upload(0, &self.nodes, &self.edges)?;
        }
        self.processor.abandon_tick()?;
        self.result = None;
        self.attempt = attempt;
        self.compute(tick)
    }

    /// The wait before a tick is computed: the run's delay before a tick computed in step with
    /// the run, so that a replica that is behind catches up, and a test's before every tick.
    /// The monitor is shown the records meanwhile, and a stop of the run ends the wait: a
    /// Ctrl-C here, or the stop another replica asked for.
    fn wait_before_tick(&mut self) -> error::Result<()> {
        let in_step = self.attempt == 0 && !self.replaying;
        let pace = if in_step { self.pace } else { Duration::ZERO };
        pause::wait(pace + self.delay.unwrap_or_default(), || {
            self.keep_view()?;
            Ok(self.interrupt.is_set() || self.is_stopping())
        })
    }

    /// Computes tick `tick` and votes for the result. `false` if the tick was committed by
    /// others while it ran here, and the work was dropped.
    pub(super) fn compute(&mut self, tick: u64) -> error::Result<bool> {
        self.set_phase("computing");
        self.balance_begin(tick);
        self.wait_before_tick()?;
        self.outputs_of = None;
        self.words = None;
        if self.attempt == 0 && self.shared().manifest().retries > 0 {
            self.keep_before()?;
        }
        if self.in_file {
            self.mark_writing()?;
        }
        // Lists past their room are read only by the ticks up to the stop they made: the GPU's
        // view buffer grows for them, once.
        if self.outgrown.is_some() {
            barrier::fit_lists(&mut self.processor, &self.targets)?;
        }
        // The lists the tick reads, as the vote names them: a barrier changes them.
        let lists = self.lists_hash();
        if self.target_fault_at.take_if(|at| *at == tick).is_some() {
            self.fault_lists()?;
        }
        let Some(outputs_kept) = self.run_chunks(tick)? else {
            return Ok(false);
        };
        let (batches, signals) = self.batches_of_tick()?;
        let mut words = self.processor.seal()?;
        let family = words.len() / digest::FAMILIES;
        if self.fault_at.take_if(|at| *at == tick).is_some() {
            self.fault(&mut words[..family])?;
        }
        let vote = self.vote_for(tick, lists, &batches, &words)?;
        self.cast(vote, batches, signals);
        if outputs_kept {
            self.outputs_of = Some(tick);
        }
        self.words = Some(words);
        self.result = Some(tick);
        self.voted = Some(tick);
        Ok(true)
    }

    /// Runs tick `tick` over the shard: in one dispatch when it stays on the GPU, and otherwise
    /// a chunk at a time, from RAM or from the file. Returns whether the outputs were kept, or
    /// `None` if the tick was committed by others meanwhile and the work was dropped for the
    /// result a replica of the group holds.
    fn run_chunks(&mut self, tick: u64) -> error::Result<Option<bool>> {
        let shape = self.shared().shape;
        if self.resident {
            let changed = self.processor.run_tick(&mut self.edges)?;
            sections::mark_changed(&mut self.changes, 0, &changed);
            return Ok(Some(true));
        }
        // The outputs of a chunk are gone with the next one: kept while the monitor looks.
        let watched = {
            let state = self.shared().state();
            let wanted = state.view_wanted;
            wanted.is_some_and(|at| at.elapsed() < VIEW_WANTED_FOR)
        } || self.feeds.outputs.is_some();
        for chunk in self.plan.chunks(shape) {
            let bytes = ChunkBytes::new(shape, &chunk);
            if self.in_file {
                self.tick_chunk_in_file(&chunk, &bytes)?;
            } else {
                let nodes = &mut self.nodes[size::to_usize_range(&bytes.nodes)];
                let edges = &mut self.edges[size::to_usize_range(&bytes.edges)];
                let changed =
                    self.processor
                        .tick_chunk(chunk.start, nodes, edges, &self.targets)?;
                sections::mark_changed(&mut self.changes, bytes.edge_records.start, &changed);
            }
            if watched {
                let room = chunk.start * OUTPUT_BYTES..chunk.end * OUTPUT_BYTES;
                self.processor
                    .read_outputs(&mut self.outputs[size::to_usize_range(&room)])?;
            }
            // "Stop": a tick someone else's result already stands for isn't finished here,
            // unless this replica is behind and computes the ticks it missed. The chunks
            // done so far are changed in place: stopping leaves only the result to take,
            // so a tick of which no replica of the group holds the result is finished, as
            // from the log (see `tick`).
            if !self.replaying && self.committed_elsewhere(tick)? {
                self.balance_out_of_step();
                if self.result_to_take(tick)? {
                    drop(self.processor.take_sent());
                    drop(self.processor.take_edits());
                    drop(self.processor.take_destinations());
                    drop(self.processor.take_connects());
                    return Ok(None);
                }
                self.replaying = true;
            }
        }
        Ok(Some(watched))
    }

    /// The test hook [`FAULT_AT_TICK`]: flips a bit of the last node record of the result in
    /// place, and makes `node_words` those of the records as they are then.
    fn fault(&mut self, node_words: &mut [u32]) -> error::Result<()> {
        if self.in_file {
            return Ok(());
        }
        if self.resident {
            self.processor.read_nodes(&mut self.nodes)?;
        }
        if let Some(byte) = self.nodes.last_mut() {
            *byte ^= 1;
        }
        if self.resident {
            self.processor.upload(0, &self.nodes, &self.edges)?;
        }
        node_words.copy_from_slice(&digest::node_words(&self.nodes));
        Ok(())
    }
}
