//! The barrier of a tick: the committed batch of every shard taken, the signals delivered,
//! the edits applied, the lists moved, and the tick ended.

use std::mem;
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use crate::commands::replica::batch::{self, BatchRecords, EMPTY_BATCH};
use crate::commands::replica::main_thread::commit::Awaited;
use crate::commands::replica::main_thread::replica_run::ReplicaRun;
use crate::commands::replica::timing::{self, WAIT};
use crate::domain::edit::Edit;
use crate::domain::vote::Batch;
use crate::engine::barrier;
use crate::platform::error;

impl ReplicaRun<'_> {
    /// The barrier of tick `tick`, whose result of this shard is in place: waits for the tick
    /// of every other shard to be committed, takes what every shard sent (its own the edits of
    /// its own synapses), delivers the signals, applies the edits, makes the lists follow, and
    /// ends the tick. `false` if the network went on without this replica and what it needs is
    /// gone.
    pub(super) fn barrier(&mut self, tick: u64) -> error::Result<bool> {
        self.set_phase("at the barrier");
        let own = self.shared().own.shard;
        let empty = Batch::of(&EMPTY_BATCH);
        let mut incoming: Vec<(u32, Arc<Vec<u8>>)> = Vec::new();
        for shard in 0..self.shared().manifest().shards() {
            // The own shard's tick is committed before its barrier: this returns at once.
            let vote = match self.await_commit(shard, tick)? {
                Awaited::Committed(vote) => vote,
                Awaited::Behind => return Ok(false),
                Awaited::Again(_) => {
                    unreachable!("a tick is computed again only before its shard's commit")
                }
            };
            if vote.components.batches[own as usize] == empty {
                continue;
            }
            let started = Instant::now();
            let batch = loop {
                if let Some(batch) = self.client.fetch_batch(shard, tick, &vote) {
                    break batch;
                }
                self.check()?;
                self.housekeeping()?;
                let later = {
                    let state = self.shared().state();
                    state
                        .tally
                        .last_committed(own, |tick| self.shared().rule(own, tick))
                };
                if later.is_some_and(|later| later > tick) {
                    return Ok(false);
                }
                if started.elapsed() > timing::give_up_after() {
                    return Err(self.stopped(&format!(
                        "no replica gave the signals of tick {tick} from shard {shard}"
                    )));
                }
                thread::sleep(WAIT);
            };
            incoming.push((shard, batch));
        }
        // The last tick's result stays for the replicas that are still on their way to it.
        let last = {
            let state = self.shared().state();
            Some(tick + 1) == state.end || Some(tick + 1) == state.stop_at
        };
        let alone = self.shared().manifest().group(own).count() == 1;
        // So does the last result under a manifest, for the replicas the next one adds.
        let changing = {
            let state = self.shared().state();
            state
                .next
                .as_ref()
                .is_some_and(|(_, from)| *from == tick + 1)
        };
        self.keep_snapshot((last && !alone) || changing)?;
        let mut signals = 0u64;
        let mut edits: Vec<Edit> = Vec::new();
        let mut taken: Vec<(u32, BatchRecords)> = Vec::new();
        for (shard, batch) in incoming {
            let mut records =
                batch::records_of(&batch).ok_or("a committed batch isn't whole records")?;
            signals += records.signals.len() as u64;
            self.processor.deliver(&mem::take(&mut records.signals))?;
            edits.append(&mut records.edits);
            taken.push((shard, records));
        }
        self.record(tick)?;
        // What the nodes read from outside in the next tick. A file never holds it: see
        // `write_file`.
        if let Some(inputs) = &self.feeds.inputs {
            let shape = self.client.shared.shape;
            self.processor.deliver(&inputs.incoming(tick + 1, shape))?;
        }
        // After what the synapses made of themselves in the tick, and read from the next on.
        self.apply_edits(edits)?;
        self.move_lists(taken)?;
        self.result = None;
        self.words = None;
        self.processor.end_tick()?;
        let dropped = mem::take(&mut self.dropped_edits);
        {
            let mut state = self.shared().state();
            state.signals_in += signals;
            state.dropped_edits += dropped;
        }
        self.balance_end(tick);
        Ok(true)
    }

    /// Applies `edits`, those of the committed batches to this shard in the tick at the
    /// barrier, to its synapses: in RAM (and on the GPU when the shard stays there), or in the
    /// file in the `file` tier, which is "being written" from the tick on.
    fn apply_edits(&mut self, edits: Vec<Edit>) -> error::Result<()> {
        if edits.is_empty() {
            return Ok(());
        }
        let shape = self.shared().shape;
        let edits = batch::edits_of_shard(edits, shape)?;
        if self.in_file {
            self.mark_writing()?;
            barrier::apply_edits_in_file(&mut self.file, &edits)?;
            return Ok(());
        }
        let records =
            barrier::apply_edits_in_ram(shape, &mut self.edges, &mut self.changes, &edits);
        if self.resident {
            self.processor.write_edges(&self.edges, &records)?;
        }
        Ok(())
    }

    /// Makes the lists follow the tick's changes of destination, and adds the synapses to add that
    /// lead into this shard, of the committed batches `taken` (each with the shard that sent it),
    /// at the barrier: after the edits and before `end_tick`. In RAM, and for the GPU while they
    /// are within the room this run planned for them; past it the run ends after this barrier
    /// ([`ReplicaRun::outgrown`]). The file gets them when it is written.
    fn move_lists(&mut self, taken: Vec<(u32, BatchRecords)>) -> error::Result<()> {
        let shape = self.shared().shape;
        let (changes, connects) = batch::list_changes(taken, shape, &self.ranges)?;
        let moved = barrier::move_lists(
            &mut self.processor,
            &mut self.targets,
            self.section_cap,
            &changes,
            &connects,
        )?;
        if !moved.written.is_empty() {
            self.targets_hash = None;
        }
        if self.outgrown.is_none() {
            self.outgrown = moved.outgrown;
        }
        Ok(())
    }
}
