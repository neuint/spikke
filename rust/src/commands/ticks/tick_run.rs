//! What the tick loops of one run share: the processor with the inboxes of the whole file, and
//! what the run takes from outside and records.

use std::ops::Range;
use std::path::PathBuf;

use crate::domain::format::{NODE_BYTES, Shape};
use crate::domain::socket_messages::LiveSignal;
use crate::domain::synapse_target::SynapseTargets;
use crate::engine::barrier::Outgrown;
use crate::engine::chunk_processor::{ChunkProcessor, OUTPUT_BYTES};
use crate::engine::graph_file::{GraphFile, Section};
use crate::engine::inputs::Inputs;
use crate::engine::options::Options;
use crate::engine::recorder::Recorder;
use crate::engine::sections::{self, IO_SLICE_BYTES};
use crate::engine::socket_io::SocketIo;
use crate::engine::watch::Watch;
use crate::platform::error;
use crate::platform::size;

/// The ticks of one run: the processor, with the inboxes of the whole file on the GPU, how many
/// ticks to run, and room for the inboxes when they come back.
pub(super) struct TickRun<'run, 'gpu> {
    pub(super) processor: &'run mut ChunkProcessor<'gpu>,
    /// The file's lists (`synapseTarget`), as the ticks so far left them; the GPU holds the view
    /// of a chunk's.
    pub(super) targets: &'run mut SynapseTargets,
    /// The most bytes `targets` may take in the run ([`section_cap`]).
    pub(super) section_cap: u64,
    pub(super) ticks: u64,
    pub(super) inboxes: Vec<u8>,
    pub(super) feeds: Feeds,
    /// What the monitor is shown of the run, when it is the run of one file.
    pub(super) watch: Option<&'run Watch>,
    /// The edge records written to the file so far: those the ticks changed.
    pub(super) edges_written: u64,
    /// The edits of the ticks so far that named a synapse that doesn't exist.
    pub(super) dropped_edits: u64,
    /// Whether the lists outgrew their room before the last tick asked for, which ended the run
    /// (see [`Moved::outgrown`]).
    pub(super) outgrown: Option<Outgrown>,
}

impl TickRun<'_, '_> {
    /// Writes what the node records don't hold of the network's state after the last tick: the
    /// inboxes, the lists and the tick count. Not stopped by Ctrl-C: the nodes are already
    /// written.
    pub(super) fn save_state(&mut self, file: &mut GraphFile) -> error::Result<()> {
        self.processor.read_inboxes(&mut self.inboxes)?;
        let mut at = 0u64;
        for slice in self.inboxes.chunks(IO_SLICE_BYTES) {
            file.write_at(Section::Inboxes, at, slice)?;
            at += slice.len() as u64;
        }
        sections::save_targets(file, self.targets)?;
        file.set_tick(self.processor.tick())
    }
}

/// What a run takes from outside and gives besides its files: `--input`, `--record`,
/// `--record-outputs` and the network file's socket.
#[derive(Default)]
pub(super) struct Feeds {
    pub(super) inputs: Option<Inputs>,
    pub(super) recorder: Option<Recorder>,
    /// The recording of the outputs.
    pub(super) outputs: Option<Recorder>,
    /// The socket clients send signals to and get the outputs from.
    pub(super) socket: Option<SocketIo>,
}

impl Feeds {
    /// Reads the input file and creates the recording that `options` name, for a run from
    /// tick count `first_tick` of the nodes `held` of the network of `shape`.
    pub(super) fn open(
        options: &Options,
        shape: Shape,
        held: Range<u64>,
        first_tick: u64,
        ticks: u64,
    ) -> error::Result<Feeds> {
        let inputs = match &options.input {
            Some(path) => {
                let total = shape.dimensions.node_count();
                let inputs = Inputs::load(path, total, shape.channels)?;
                println!(
                    "input: {} signal(s) for the ticks of this run in {}",
                    inputs.count_in(&(first_tick..first_tick + ticks)),
                    path.display()
                );
                Some(inputs)
            }
            None => None,
        };
        let range = options.record_nodes.clone().unwrap_or(held.clone());
        if range.start < held.start || range.end > held.end {
            return Err(format!(
                "--record-nodes {}..{}: this run holds nodes {}..{}",
                range.start, range.end, held.start, held.end
            )
            .into());
        }
        let record = |path: Option<&PathBuf>, what: &str, record_bytes: u64| match path {
            Some(path) => {
                println!(
                    "recording {what} {}..{} after every tick in {}",
                    range.start,
                    range.end,
                    path.display()
                );
                let range = range.clone();
                Recorder::create(path, shape.network, range, first_tick, record_bytes).map(Some)
            }
            None => Ok(None),
        };
        Ok(Feeds {
            recorder: record(options.record.as_ref(), "nodes", NODE_BYTES)?,
            outputs: record(
                options.record_outputs.as_ref(),
                "the outputs of nodes",
                OUTPUT_BYTES,
            )?,
            inputs,
            socket: None,
        })
    }

    /// Whether the outputs of the nodes are read back after every tick: for a recording or
    /// for the socket.
    pub(super) fn wants_outputs(&self) -> bool {
        let socket = self.socket.as_ref().is_some_and(SocketIo::wants_outputs);
        self.outputs.is_some() || socket
    }

    /// Gives the outputs of the tick under way of consecutive nodes from `first_node` to the
    /// recording and the socket.
    pub(super) fn record_outputs(&mut self, first_node: u64, outputs: &[u8]) -> error::Result<()> {
        if let Some(socket) = &mut self.socket {
            socket.outputs(first_node, outputs);
        }
        match &mut self.outputs {
            Some(recorder) => recorder.records(first_node, outputs),
            None => Ok(()),
        }
    }

    /// Sends the socket's clients the outputs of the tick that left the tick count `tick`.
    pub(super) fn end_tick(&mut self, tick: u64) {
        if let Some(socket) = &mut self.socket {
            socket.end_tick(tick);
        }
    }

    /// The signals the socket's clients sent for the next tick.
    pub(super) fn take_live(&self) -> Vec<LiveSignal> {
        self.socket.as_ref().map(SocketIo::take).unwrap_or_default()
    }

    /// Room for the outputs of `nodes` nodes in a tick, if they are read back.
    pub(super) fn output_room(&self, nodes: u64) -> Option<Vec<u8>> {
        self.wants_outputs()
            .then(|| vec![0u8; size::to_usize(nodes * OUTPUT_BYTES)])
    }

    /// Adds what the nodes of `processor`'s file read from outside in the tick after the one
    /// that is about to end: the input file's signals of that tick and `live`, those the
    /// socket's clients sent. Not after the last tick of a run: a file never holds an input.
    pub(super) fn deliver_next(
        &self,
        processor: &mut ChunkProcessor,
        shape: Shape,
        live: &[LiveSignal],
    ) -> error::Result<()> {
        let mut incoming = match &self.inputs {
            Some(inputs) => inputs.incoming(processor.tick() + 1, shape),
            None => Vec::new(),
        };
        incoming.extend(SocketIo::incoming(live, shape));
        if self.inputs.is_some() || !incoming.is_empty() {
            processor.deliver(&incoming)?;
        }
        Ok(())
    }

    /// Ends the recording, if there is one, and says what it holds.
    pub(super) fn finish(&mut self) -> error::Result<()> {
        if let Some(recorder) = self.recorder.take() {
            println!("recorded {} tick(s)", recorder.finish()?);
        }
        if let Some(recorder) = self.outputs.take() {
            println!("recorded the outputs of {} tick(s)", recorder.finish()?);
        }
        Ok(())
    }
}
