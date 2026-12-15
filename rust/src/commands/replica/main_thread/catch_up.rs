//! Taking the committed result of a tick from the group in place of computing it.

use std::thread;
use std::time::Instant;

use crate::commands::replica::client::Base;
use crate::commands::replica::main_thread::replica_run::{ReplicaRun, Stop};
use crate::commands::replica::timing::{self, WAIT};
use crate::platform::error;
use crate::platform::size;

impl ReplicaRun<'_> {
    /// The state this replica holds whole, if it does: what a result it takes is compared
    /// with, so that only the blocks that differ come.
    fn base(&mut self) -> error::Result<Option<Base>> {
        let Some(words) = self.words.take() else {
            return Ok(None);
        };
        if self.resident {
            self.processor.read_nodes(&mut self.nodes)?;
        }
        let mut inboxes = vec![0u8; size::to_usize(self.shared().shape.inbox_section_bytes())];
        self.processor.read_next_inboxes(&mut inboxes)?;
        let edges = self.edges.clone();
        Ok(Some(Base {
            words,
            nodes: self.nodes.clone(),
            inboxes,
            edges,
        }))
    }

    /// Takes the result of tick `from` or a later one from the replica's group in place of
    /// computing it, and returns the tick it is of.
    pub(super) fn catch_up(&mut self, from: u64) -> error::Result<u64> {
        self.set_phase("catching up");
        self.balance_out_of_step();
        if self.in_file {
            return self.catch_up_in_file(from);
        }
        let mut base = self.base()?;
        let lists = Some(self.held_lists());
        self.result = None;
        self.dropped_edits = 0;
        let started = Instant::now();
        loop {
            self.check()?;
            if self.interrupt.is_set() && !self.stop_requested {
                self.request_stop(Stop::CtrlC);
            }
            if let Some((snapshot, targets)) = self.client.fetch_result(from, &mut base, lists)? {
                self.nodes = snapshot.nodes;
                self.edges = snapshot.edges;
                // A result taken whole: the file gets every edge of it.
                self.changes.mark_all();
                if self.resident {
                    self.processor.upload(0, &self.nodes, &self.edges)?;
                }
                self.processor.set_next_inboxes(&snapshot.inboxes)?;
                self.processor.set_tick(snapshot.tick);
                drop(self.processor.take_sent());
                self.take_lists(targets)?;
                self.words = Some(snapshot.words);
                self.result = Some(snapshot.tick);
                return Ok(snapshot.tick);
            }
            if started.elapsed() > timing::give_up_after() {
                return Err(self.stopped(&format!(
                    "shard {} went on to tick {from} without this replica, and no replica of it \
                     gave the result: run spikke sync when one is up",
                    self.shared().own.shard
                )));
            }
            thread::sleep(WAIT);
        }
    }

    /// [`ReplicaRun::catch_up`] in the `file` tier: what comes goes into the file.
    fn catch_up_in_file(&mut self, from: u64) -> error::Result<u64> {
        // What the file holds whole, if anything: this replica's own result of a tick.
        let mut own = match self.words.take() {
            Some(words) => {
                let shape = self.shared().shape;
                let mut inboxes = vec![0u8; size::to_usize(shape.inbox_section_bytes())];
                self.processor.read_next_inboxes(&mut inboxes)?;
                Some((words, inboxes))
            }
            None => None,
        };
        let lists = Some(self.held_lists());
        self.result = None;
        self.dropped_edits = 0;
        self.mark_writing()?;
        let started = Instant::now();
        loop {
            self.check()?;
            if self.interrupt.is_set() && !self.stop_requested {
                self.request_stop(Stop::CtrlC);
            }
            let taken = self
                .client
                .fetch_result_in_file(from, &mut self.file, &mut own, lists)?;
            if let Some(taken) = taken {
                self.processor.set_next_inboxes(&taken.inboxes)?;
                self.processor.set_tick(taken.tick);
                drop(self.processor.take_sent());
                self.take_lists(taken.targets)?;
                self.words = Some(taken.words);
                self.result = Some(taken.tick);
                return Ok(taken.tick);
            }
            if started.elapsed() > timing::give_up_after() {
                return Err(self.stopped(&format!(
                    "shard {} went on to tick {from} without this replica, and no replica of it \
                     gave the result: run spikke sync when one is up",
                    self.shared().own.shard
                )));
            }
            thread::sleep(WAIT);
        }
    }
}
