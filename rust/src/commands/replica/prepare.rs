//! What a replica does before its threads start: the plan made from its lists, the socket and
//! the link, and the records loaded for the first tick.

use std::net::TcpListener;
use std::path::Path;

use crate::commands::replica::main_thread::Loaded;
use crate::commands::replica::run_replica;
use crate::domain::manifest::{Manifest, Replica};
use crate::domain::model::Model;
use crate::domain::plan::{self, Asks, KeptLists, Plan, Tier};
use crate::domain::synapse_target::{ListSizes, SynapseTargets};
use crate::engine::barrier;
use crate::engine::chunk_processor::ChunkProcessor;
use crate::engine::graph_file::{GraphFile, Section};
use crate::engine::options::Options;
use crate::engine::planning;
use crate::engine::report;
use crate::engine::sections::{self, IO_SLICE_BYTES, Outcome, Transfer};
use crate::platform::error;
use crate::platform::gpu::Gpu;
use crate::platform::identity::Identity;
use crate::platform::interrupt::Interrupt;
use crate::platform::link::Link;
use crate::platform::progress;
use crate::platform::size;

/// The plan of a replica's run, and the lists it was made from.
pub(super) struct Planned {
    plan: Plan,
    targets: SynapseTargets,
    /// The most bytes the lists may take in the run (`planning::section_cap`).
    section_cap: u64,
    /// The longest lists taken from another replica: lists past the room are still taken up to
    /// what the run may hold of them, and stop it.
    lists_bound: u64,
    low_disk: bool,
}

/// Reads the lists of `file` and plans the run from them, prints the graph, the model and the
/// plan, and checks the disk the file is overwritten on. The lists stay whole in RAM for the
/// run, and the GPU holds the view of a chunk's: a section past the RAM budget is refused by its
/// length, before it is read. Every shard's batches carry its changes of destination, and a
/// replica keeps those of the last `log` ticks of `manifest`, which the plan leaves room for.
/// Refuses a shard that stays in its file when the manifest sets `retries`.
pub(super) fn plan_from_lists(
    file: &GraphFile,
    gpu: &Gpu,
    model: &Model,
    manifest: &Manifest,
    options: &Options,
    interrupt: &Interrupt,
) -> error::Result<Planned> {
    let path = file.path();
    let shown = path.display();
    let (shape, first_tick) = (file.shape(), file.tick());
    let limits = gpu.plan_limits();
    let asks = Asks::from(model);
    let barrier =
        plan::Barrier::of_replica(shape, asks, u64::from(shape.shard.count()), manifest.log);
    let kept = KeptLists {
        section: file.targets_len(),
        shape,
        barrier,
    };
    planning::check_lists_fit_ram(&[kept], &limits, options)?;
    let Some(targets) = sections::read_targets(file, kept.bound(), interrupt)? else {
        return Err(format!("interrupted: {shown} unchanged").into());
    };
    let section_cap = planning::section_cap(file.targets_len());
    let lists_bound = kept.bound();
    let lists = ListSizes::from(&targets);
    let (plan, budgets) = planning::plan_file(shape, asks, &lists, &barrier, &limits, options)?;
    drop(lists);
    println!("Using {}", gpu.describe());
    report::print_graph(path, shape);
    report::print_model(shape, options, first_tick);
    report::print_plan(&plan, &budgets, shape);
    if plan.tier == Tier::File && manifest.retries > 0 {
        return Err(format!(
            "{shown} doesn't fit the RAM budget ({}), and the network file sets retries: to compute \
             a tick again a replica keeps the records before it, which the file tier has no room \
             for. Raise --ram-budget, split the network into more shards, or run without retries",
            progress::human_bytes(budgets.ram_bytes)
        )
        .into());
    }
    let low_disk = planning::check_disk_to_overwrite(path, file.file_len(), &kept, options)?;
    Ok(Planned {
        plan,
        targets,
        section_cap,
        lists_bound,
        low_disk,
    })
}

/// Opens the socket the other replicas connect to, at `listen` or the address `manifest` gives
/// this replica, `own`, and the link, which accepts only the keys of the manifest's other
/// replicas.
pub(super) fn listen(
    listen: Option<&str>,
    manifest: &Manifest,
    identity: &Identity,
    own: &Replica,
) -> error::Result<(TcpListener, Link)> {
    let address = listen.unwrap_or(&own.address);
    let socket = TcpListener::bind(address)
        .map_err(|e| format!("listening for the other replicas on {address}: {e}"))?;
    socket
        .set_nonblocking(true)
        .map_err(|e| format!("setting up the socket on {address}: {e}"))?;
    let link = Link::try_new(identity, manifest.peers_of(&own.name))?;
    println!(
        "replica '{}' of shard {}/{}: quorum {} of {} replica(s), listening on {address}",
        own.name,
        own.shard,
        manifest.shards(),
        manifest.quorum(own.shard),
        manifest.group(own.shard).count()
    );
    Ok((socket, link))
}

/// Builds the processor of the shard in `file` and loads what its first tick reads: the inboxes,
/// with the inputs of that tick, and, unless the shard stays in its file (the `file` tier), its
/// records. A shard that is one chunk is uploaded to stay on the GPU, with the view of its lists.
pub(super) fn load<'gpu>(
    file: GraphFile,
    planned: Planned,
    gpu: &'gpu Gpu,
    model: &Model,
    options: &Options,
    interrupt: &Interrupt,
) -> error::Result<Loaded<'gpu>> {
    let Planned {
        plan,
        targets,
        section_cap,
        lists_bound,
        low_disk,
    } = planned;
    let (shape, first_tick) = (file.shape(), file.tick());
    let in_file = plan.tier == Tier::File;
    let resident = plan.chunk_count == 1 && !in_file;
    let mut processor = ChunkProcessor::try_new(
        gpu,
        shape,
        plan.chunk_nodes,
        plan.view_capacity,
        model,
        first_tick,
    )?;
    // In the file tier the records stay in the file.
    let held = |bytes: u64| if in_file { 0 } else { size::to_usize(bytes) };
    let mut nodes = vec![0u8; held(shape.node_section_bytes())];
    let mut edges = vec![0u8; held(shape.edge_section_bytes())];
    let mut inboxes = vec![0u8; size::to_usize(shape.inbox_section_bytes())];
    let loaded = sections::read_slices(
        &file,
        Section::Inboxes,
        0,
        &mut inboxes,
        IO_SLICE_BYTES,
        None,
        interrupt,
    )?;
    if loaded == Transfer::Stopped
        || (!in_file
            && sections::load_sections(&file, &plan, &mut nodes, &mut edges, interrupt)?
                != Outcome::Finished)
    {
        return Err(format!("interrupted: {} unchanged", file.path().display()).into());
    }
    let feeds = run_replica::open_feeds(options, shape)?;
    if let Some(inputs) = &feeds.inputs {
        inputs.add_to_inboxes(first_tick, shape, &mut inboxes);
    }
    processor.set_inboxes(&inboxes)?;
    drop(inboxes);
    if resident {
        processor.upload(0, &nodes, &edges)?;
        barrier::upload_lists(&mut processor, &targets)?;
    }
    Ok(Loaded {
        file,
        plan,
        processor,
        targets,
        section_cap,
        lists_bound,
        nodes,
        edges,
        in_file,
        resident,
        low_disk,
        feeds,
    })
}

/// Warns that the run overwrites the file at `path` in place, and what an interruption leaves.
pub(super) fn warn_of_overwrite(path: &Path, manifest: &Manifest, loaded: &Loaded) {
    let (in_file, low_disk) = (loaded.in_file, loaded.low_disk);
    eprintln!(
        "WARNING: {} is {}{}. Interrupting {} (crash, power loss, a second Ctrl-C) leaves \
         it corrupted; spikke sync repairs it from the other replicas of its shard.{}",
        path.display(),
        if in_file {
            "overwritten in place, tick by tick (the file tier), and made whole when the run ends"
        } else {
            "overwritten in place when the run ends"
        },
        if manifest.checkpoint > 0 {
            format!(" and every {} ticks", manifest.checkpoint)
        } else {
            String::new()
        },
        if in_file { "the run" } else { "a write" },
        if low_disk {
            " The disk may also fill up before a write finishes."
        } else {
            ""
        }
    );
}
