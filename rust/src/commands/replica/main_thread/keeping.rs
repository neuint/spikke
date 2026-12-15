//! Copies of the shard kept for others: the result of a tick for replicas that take it, and
//! the view for the monitor.

use std::fs::{self, File};
use std::sync::Arc;
use std::time::Instant;

use crate::commands::replica::main_thread::replica_run::ReplicaRun;
use crate::commands::replica::shared::{Snapshot, View};
use crate::commands::replica::timing::{VIEW_EVERY, VIEW_WANTED_FOR};
use crate::engine::graph_file::Section;
use crate::engine::sections::IO_SLICE_BYTES;
use crate::platform::error;
use crate::platform::size;

impl ReplicaRun<'_> {
    /// Copies the result of the tick, while it is still apart from what other shards sent,
    /// for the replicas that ask for it. Only when one asked, when one of the group voted for
    /// another result, or `always`.
    pub(super) fn keep_snapshot(&mut self, always: bool) -> error::Result<()> {
        let Some(tick) = self.result else {
            return Ok(());
        };
        // Only a committed result is kept: one that isn't could be nobody's, and would take
        // the place of the last one a replica that joins can go on from.
        if !self.committed_elsewhere(tick)? {
            return Ok(());
        }
        {
            let state = self.shared().state();
            let held = state
                .snapshot
                .as_ref()
                .is_some_and(|held| held.tick == tick);
            // A replica of the group that voted for another result will ask for this one, and
            // takes only the blocks that differ if it is of the same tick as its own.
            let own = self.shared().own.shard;
            let key = self.identity.public_key();
            let votes = state.tally.votes(own, tick);
            let mine = votes.iter().filter(|vote| vote.replica == key);
            let mine = mine.max_by_key(|vote| vote.attempt);
            let disagreed = mine.is_some_and(|mine| {
                let same = votes.iter().filter(|vote| vote.attempt == mine.attempt);
                same.into_iter().any(|vote| vote.digest != mine.digest)
            });
            if held || !(state.snapshot_wanted || always || disagreed) {
                return Ok(());
            }
        }
        if self.resident {
            self.processor.read_nodes(&mut self.nodes)?;
        }
        let mut inboxes = vec![0u8; size::to_usize(self.shared().shape.inbox_section_bytes())];
        self.processor.read_next_inboxes(&mut inboxes)?;
        // Empty in the file tier, like the nodes: the copy is in `kept`.
        let edges = self.edges.clone();
        let kept = if self.in_file {
            match self.keep_in_file() {
                Ok(kept) => Some(kept),
                Err(err) => {
                    eprintln!(
                        "WARNING: the result of tick {tick} isn't kept for the other replicas: \
                         {err}"
                    );
                    return Ok(());
                }
            }
        } else {
            None
        };
        // Empty in the file tier too: the copy is in `kept`.
        let targets = if self.in_file {
            Vec::new()
        } else {
            self.targets.as_bytes().to_vec()
        };
        let snapshot = Snapshot {
            tick,
            nodes: self.nodes.clone(),
            inboxes,
            edges,
            targets,
            words: self.words.clone().unwrap_or_default(),
            kept,
        };
        let mut state = self.shared().state();
        state.snapshot = Some(Arc::new(snapshot));
        state.snapshot_wanted = false;
        Ok(())
    }

    /// The `file` tier: copies the node and the edge records from the replica's file to a new
    /// file beside it, for the replicas that ask for this result while the next ticks change
    /// the replica's file, and the lists after them (from RAM: the file gets them when it is
    /// written). The copy has no name: it is gone when nobody holds it any more, also if the run
    /// dies.
    fn keep_in_file(&mut self) -> error::Result<File> {
        use std::os::unix::fs::FileExt;
        let shape = self.shared().shape;
        let path = self.file.path();
        let name = path
            .file_name()
            .map_or_else(Default::default, |name| name.to_os_string());
        let mut beside = name;
        beside.push(format!(".result.{}", std::process::id()));
        let beside = path.with_file_name(beside);
        let kept = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&beside)
            .map_err(|e| format!("creating {}: {e}", beside.display()))?;
        fs::remove_file(&beside).map_err(|e| format!("removing {}: {e}", beside.display()))?;
        let sections = [
            (Section::Nodes, shape.node_section_bytes()),
            (Section::Edges, shape.edge_section_bytes()),
        ];
        let mut buf: Vec<u8> = Vec::new();
        let mut written = 0u64;
        for (section, size) in sections {
            let mut at = 0u64;
            while at < size {
                buf.resize(size::to_usize(size - at).min(IO_SLICE_BYTES), 0);
                self.file.read_at(section, at, &mut buf)?;
                kept.write_all_at(&buf, written)
                    .map_err(|e| format!("copying the result beside {}: {e}", path.display()))?;
                at += buf.len() as u64;
                written += buf.len() as u64;
            }
        }
        for slice in self.targets.as_bytes().chunks(IO_SLICE_BYTES) {
            kept.write_all_at(slice, written)
                .map_err(|e| format!("copying the result beside {}: {e}", path.display()))?;
            written += slice.len() as u64;
        }
        Ok(kept)
    }

    /// Copies the shard for the monitor, when it asked for records a moment ago. Only between
    /// two ticks: the copy is what a file written now would hold.
    pub(super) fn keep_view(&mut self) -> error::Result<()> {
        let tick = self.processor.tick();
        {
            let mut state = self.shared().state();
            let wanted = state
                .view_wanted
                .is_some_and(|at| at.elapsed() < VIEW_WANTED_FOR);
            if !wanted {
                state.view = None;
                state.view_checked = None;
                return Ok(());
            }
            // The file tier holds no copy to show: the monitor is told so at once.
            if self.in_file {
                state.view = None;
                state.view_checked = Some(Instant::now());
                drop(state);
                self.shared().changed.notify_all();
                return Ok(());
            }
            let current = state.view.as_ref().is_some_and(|view| view.tick == tick);
            let recent = state
                .view_checked
                .is_some_and(|checked| checked.elapsed() < VIEW_EVERY);
            if current {
                state.view_checked = Some(Instant::now());
            }
            if current || (recent && state.view.is_some()) {
                drop(state);
                self.shared().changed.notify_all();
                return Ok(());
            }
        }
        if self.resident {
            self.processor.read_nodes(&mut self.nodes)?;
        }
        let mut inboxes = vec![0u8; size::to_usize(self.shared().shape.inbox_section_bytes())];
        self.processor.read_inboxes(&mut inboxes)?;
        let outputs = if tick > 0 && self.outputs_of == Some(tick - 1) {
            if self.resident {
                self.processor.read_outputs(&mut self.outputs)?;
            }
            Some(self.outputs.clone())
        } else {
            None
        };
        let edges = self.edges.clone();
        let view = View {
            tick,
            nodes: self.nodes.clone(),
            inboxes,
            outputs,
            edges,
        };
        let mut state = self.shared().state();
        state.view = Some(Arc::new(view));
        state.view_checked = Some(Instant::now());
        drop(state);
        self.shared().changed.notify_all();
        Ok(())
    }
}
