//! One part of a network in a run of all its parts, and loading it.

use std::path::PathBuf;

use crate::commands::ticks::in_ram::Resident;
use crate::commands::ticks::tick_run::Feeds;
use crate::domain::edge_changes::EdgeChanges;
use crate::domain::model::Model;
use crate::domain::plan::{Budgets, KeptLists, Plan, Tier};
use crate::domain::synapse_target::SynapseTargets;
use crate::engine::chunk_processor::{ChunkProcessor, OUTPUT_BYTES};
use crate::engine::graph_file::{GraphFile, Section};
use crate::engine::options::Options;
use crate::engine::planning;
use crate::engine::report;
use crate::engine::sections::{self, IO_SLICE_BYTES, Outcome, Transfer};
use crate::engine::watch::Watch;
use crate::platform::error;
use crate::platform::gpu::Gpu;
use crate::platform::interrupt::Interrupt;
use crate::platform::size;

/// One part of a network in a run of all its parts: its file, its plan and its records in RAM.
pub(super) struct Part<'gpu> {
    pub(super) path: PathBuf,
    pub(super) file: GraphFile,
    pub(super) plan: Plan,
    pub(super) processor: ChunkProcessor<'gpu>,
    /// The part's lists (`synapseTarget`), held whole in RAM for the run; the GPU holds the view
    /// of a chunk's.
    pub(super) targets: SynapseTargets,
    /// The most bytes `targets` may take in the run ([`section_cap`]).
    pub(super) section_cap: u64,
    pub(super) nodes: Vec<u8>,
    pub(super) edges: Vec<u8>,
    /// The edge records the ticks changed and the file doesn't hold yet: of the whole part
    /// when it is held in RAM, of the chunk being run when it is in its file.
    pub(super) changes: EdgeChanges,
    /// The edge records written to the file so far.
    pub(super) edges_written: u64,
    /// Room for the outputs of a tick: of the part when it is held in RAM, of a chunk when it
    /// is in its file and they are recorded.
    pub(super) outputs: Option<Vec<u8>>,
    pub(super) resident: Resident,
    pub(super) low_disk: bool,
    /// Whether the part stays in its file (the `file` tier): `nodes` and `edges` then hold
    /// one chunk at a time.
    pub(super) in_file: bool,
}

/// One part before it is loaded: its file, the lists read from it and the plan made for it.
pub(super) struct Planned<'run> {
    pub(super) path: PathBuf,
    pub(super) file: GraphFile,
    pub(super) targets: SynapseTargets,
    pub(super) plan: Plan,
    /// The budgets `plan` was made in.
    pub(super) budgets: Budgets,
    pub(super) kept: &'run KeptLists,
}

/// What every part of a run is loaded with.
pub(super) struct Loading<'run, 'gpu> {
    pub(super) gpu: &'gpu Gpu,
    pub(super) model: &'run Model,
    pub(super) feeds: &'run Feeds,
    pub(super) first_tick: u64,
    /// The ticks the run was asked for.
    pub(super) ticks: u64,
    pub(super) options: &'run Options,
    pub(super) interrupt: &'run Interrupt,
}

impl<'gpu> Part<'gpu> {
    /// Loads a part for the run: prints its graph and its plan, checks the disk it will be
    /// written on, builds its processor, reads its inboxes and, unless it stays in its file,
    /// its records, and adds the inputs of the first tick. Returns it with the monitor's side
    /// of it.
    pub(super) fn load(planned: Planned, with: &Loading<'_, 'gpu>) -> error::Result<(Self, Watch)> {
        let Planned {
            path,
            file,
            targets,
            plan,
            budgets,
            kept,
        } = planned;
        let shape = file.shape();
        let section_cap = planning::section_cap(file.targets_len());
        report::print_graph(&path, shape);
        report::print_plan(&plan, &budgets, shape);
        // A part that doesn't fit its share of the RAM stays in its file, like a file run alone.
        let in_file = plan.tier == Tier::File;
        let low_disk =
            planning::check_disk_to_overwrite(&path, file.file_len(), kept, with.options)?;
        let mut processor = ChunkProcessor::try_new(
            with.gpu,
            shape,
            plan.chunk_nodes,
            plan.view_capacity,
            with.model,
            with.first_tick,
        )?;
        let mut nodes: Vec<u8> = Vec::new();
        let mut edges: Vec<u8> = Vec::new();
        let mut inboxes = vec![0u8; size::to_usize(shape.inbox_section_bytes())];
        let loaded = sections::read_slices(
            &file,
            Section::Inboxes,
            0,
            &mut inboxes,
            IO_SLICE_BYTES,
            None,
            with.interrupt,
        )?;
        let mut stopped = loaded == Transfer::Stopped;
        if !stopped && !in_file {
            nodes = vec![0u8; size::to_usize(shape.node_section_bytes())];
            edges = vec![0u8; size::to_usize(shape.edge_section_bytes())];
            let loaded =
                sections::load_sections(&file, &plan, &mut nodes, &mut edges, with.interrupt)?;
            stopped = loaded != Outcome::Finished;
        }
        if stopped {
            return Err("interrupted: every file unchanged".into());
        }
        if let Some(inputs) = &with.feeds.inputs {
            inputs.add_to_inboxes(with.first_tick, shape, &mut inboxes);
        }
        processor.set_inboxes(&inboxes)?;
        let resident = if in_file {
            Resident::NONE
        } else {
            Resident::start(&mut processor, &plan, &nodes, &edges, &targets)?
        };
        let watch = Watch::open(
            &path,
            shape,
            plan.tier,
            with.gpu.describe(),
            with.first_tick,
            with.first_tick + with.ticks,
        );
        let outputs = if in_file {
            with.feeds.output_room(0)
        } else {
            Some(vec![0u8; size::to_usize(shape.nodes * OUTPUT_BYTES)])
        };
        let changes = EdgeChanges::new(if in_file {
            plan.chunk_nodes * shape.edges_per_node
        } else {
            shape.edge_count()
        });
        let part = Part {
            path,
            file,
            plan,
            processor,
            targets,
            section_cap,
            nodes,
            edges,
            changes,
            edges_written: 0,
            outputs,
            resident,
            low_disk,
            in_file,
        };
        Ok((part, watch))
    }
}
