//! Writing the state over the replica's file: status flag first, cleared after the sync.

use std::error::Error;

use crate::commands::replica::main_thread::replica_run::ReplicaRun;
use crate::domain::edge_changes::EdgeChanges;
use crate::domain::events;
use crate::domain::format::Status;
use crate::domain::synapse_target::SynapseTargets;
use crate::engine::graph_file::{GraphFile, Section};
use crate::engine::sections::{self, IO_SLICE_BYTES};
use crate::platform::error;
use crate::platform::interrupt::Interrupt;
use crate::platform::size;

/// What a replica whose shard is held in RAM writes over its file.
struct Held<'a> {
    nodes: &'a [u8],
    edges: &'a [u8],
    /// The edge records changed since the file was last written: the only ones written.
    changes: &'a EdgeChanges,
    inboxes: &'a [u8],
    /// Written only when they changed since the file was last written.
    targets: &'a mut SynapseTargets,
}

/// Writes the nodes, of the edges the records `held.changes` names, the inboxes, the lists and
/// `tick` over `file`: the status flag is set to "being written" and synced first, and cleared
/// only after the final sync.
fn write_state(
    file: &mut GraphFile,
    interrupt: &Interrupt,
    held: Held,
    tick: u64,
) -> error::Result<()> {
    let Held {
        nodes,
        edges,
        changes,
        inboxes,
        targets,
    } = held;
    let shown = file.path().display().to_string();
    interrupt.note_existing_file(file.path());
    interrupt.start_overwrite(|| file.set_status(Status::Writing))?;
    let corrupted = |err: Box<dyn Error>| format!("{err}; {shown} is corrupted");
    let mut write = || -> error::Result<()> {
        for (section, bytes) in [(Section::Nodes, nodes), (Section::Inboxes, inboxes)] {
            let mut at = 0;
            for slice in bytes.chunks(IO_SLICE_BYTES) {
                file.write_at(section, at, slice)?;
                at += slice.len() as u64;
            }
        }
        sections::write_changed_edges(file, 0, edges, changes)?;
        sections::save_targets(file, targets)?;
        file.set_tick(tick)?;
        file.sync()
    };
    write().map_err(corrupted)?;
    interrupt
        .complete_file(|| file.set_status(Status::Complete))
        .map_err(corrupted)?;
    Ok(())
}

impl ReplicaRun<'_> {
    /// Writes the state the replica is at over its file: node and edge records, inboxes, lists
    /// and the tick, with the status flag set first and cleared after the sync.
    pub fn write_file(&mut self) -> error::Result<()> {
        self.set_phase("writing its file");
        let shape = self.shared().shape;
        if self.resident {
            self.processor.read_nodes(&mut self.nodes)?;
        }
        let mut inboxes = vec![0u8; size::to_usize(shape.inbox_section_bytes())];
        self.processor.read_inboxes(&mut inboxes)?;
        let tick = self.processor.tick();
        // The inboxes on the GPU hold what the next tick reads from outside; a file doesn't.
        if let Some(inputs) = &self.feeds.inputs {
            inputs.remove_from_inboxes(tick, shape, &mut inboxes);
        }
        if self.in_file {
            // The records are in the file already: the inboxes and the tick make it whole.
            self.mark_writing()?;
            let shown = self.path();
            let corrupted = |err: Box<dyn Error>| format!("{err}; {shown} is corrupted");
            let (file, targets) = (&mut self.file, &mut self.targets);
            let mut write = || -> error::Result<()> {
                let mut at = 0u64;
                for slice in inboxes.chunks(IO_SLICE_BYTES) {
                    file.write_at(Section::Inboxes, at, slice)?;
                    at += slice.len() as u64;
                }
                sections::save_targets(file, targets)?;
                file.set_tick(tick)?;
                file.sync()
            };
            write().map_err(corrupted)?;
            let path = file.path().to_path_buf();
            self.interrupt
                .complete_file_of(&path, || file.set_status(Status::Complete))
                .map_err(corrupted)?;
            self.file_whole = true;
            self.written = tick;
            self.wrote(tick);
            return Ok(());
        }
        write_state(
            &mut self.file,
            self.interrupt,
            Held {
                nodes: &self.nodes,
                edges: &self.edges,
                changes: &self.changes,
                inboxes: &inboxes,
                targets: &mut self.targets,
            },
            tick,
        )?;
        self.changes.clear();
        self.written = tick;
        self.wrote(tick);
        Ok(())
    }

    /// Tells the monitor's page that the file holds tick count `tick`.
    fn wrote(&self, tick: u64) {
        let text = format!("wrote {} at tick {tick}", self.path());
        self.shared().note(events::Kind::Run, &text);
        self.shared().keep_history(self.file.path());
    }
}
