//! Runs a parsed [`Command`]: checks, planning, the chunk loops of each tier, and the messages
//! on stdout.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::mem;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use aws_lc_rs::digest::{Context, SHA256};

use crate::chunk_processor::{ChunkProcessor, Incoming, OUTPUT_BYTES, Sent};
use crate::cli::{Command, KeyAction, Options};
use crate::format::{NODE_BYTES, Shape, Shard, Status};
use crate::gpu::{self, Gpu};
use crate::graph_file::{GraphFile, Section};
use crate::identity::Identity;
use crate::inputs::Inputs;
use crate::interrupt::Interrupt;
use crate::model::Model;
use crate::monitor_server;
use crate::plan::{self, Budgets, Plan, Tier};
use crate::progress::{self, Phase, Progress};
use crate::recorder::Recorder;
use crate::replica;
use crate::system;
use crate::watch::{self, Phase as RunPhase, View, Watch};

/// Executes `command`.
pub fn run(command: Command) -> gpu::Result<()> {
    match command {
        Command::Help => {
            print_usage();
            Ok(())
        }
        Command::Info => gpu::print_adapters(),
        Command::New {
            mut shape,
            network,
            out,
            options,
        } => {
            shape.network = match network {
                Some(network) => network,
                None => system::random_u64()?,
            };
            create(shape, &out, &options)
        }
        Command::Process {
            paths,
            ticks,
            options,
        } => match paths.as_slice() {
            [path] => run_ticks(path, ticks, &options),
            _ => run_shards(&paths, ticks, &options),
        },
        Command::Monitor {
            paths,
            port,
            dev_origin,
            link,
        } => monitor_server::serve(&paths, port, dev_origin, link.as_ref()),
        Command::Replica {
            path,
            ticks,
            options,
            replica: settings,
        } => replica::run(&path, ticks, &options, &settings),
        Command::Sync {
            path,
            replica: settings,
        } => replica::sync(&path, &settings),
        Command::Digest { paths } => digest(&paths),
        Command::Key { action, path } => key(action, &path),
    }
}

/// What goes into the digest before the sections, so that a change to what the digest covers
/// gives other digests.
const DIGEST_LABEL: &[u8] = b"spikke network state 1";

/// Prints the tick and the SHA-256 of the state of the network in `paths`, one file or all its
/// parts: the space, the edges per node, the network id, the model, the tick, and then the node
/// records, the edge records and the inboxes of the whole network in node order. Parts give
/// what the whole network in one file gives. The files are only read.
fn digest(paths: &[PathBuf]) -> gpu::Result<()> {
    let mut files: Vec<(PathBuf, GraphFile)> = Vec::new();
    for path in paths {
        files.push((path.clone(), GraphFile::open_read_only(path)?));
    }
    let files = check_parts(files)?;
    let (shape, tick) = (files[0].1.shape(), files[0].1.tick());
    let mut context = Context::new(&SHA256);
    context.update(DIGEST_LABEL);
    context.update(bytemuck::cast_slice(&shape.dimensions.sizes()));
    for field in [shape.edges_per_node, shape.network, shape.model, tick] {
        context.update(&field.to_le_bytes());
    }
    context.update(&shape.channels.to_le_bytes());
    let interrupt = Interrupt::install()?;
    let total: u64 = files
        .iter()
        .map(|(_, file)| file.shape().total_bytes() + file.shape().inbox_section_bytes())
        .sum();
    let bar = Progress::start(Phase::Loading, total);
    let mut slice = vec![0u8; IO_SLICE_BYTES];
    for section in [Section::Nodes, Section::Edges, Section::Inboxes] {
        for (_, file) in &files {
            let shape = file.shape();
            let bytes = match section {
                Section::Nodes => shape.node_section_bytes(),
                Section::Edges => shape.edge_section_bytes(),
                Section::Inboxes => shape.inbox_section_bytes(),
            };
            let mut at = 0u64;
            while at < bytes {
                if interrupt.is_set() {
                    return Err("interrupted: nothing was written".into());
                }
                let len = to_usize((bytes - at).min(IO_SLICE_BYTES as u64));
                file.read_at(section, at, &mut slice[..len])?;
                context.update(&slice[..len]);
                bar.advance(len as u64);
                at += len as u64;
            }
        }
    }
    bar.finish();
    let hex: String = context
        .finish()
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    println!("network {:016x} at tick {tick}: {hex}", shape.network);
    Ok(())
}

/// Makes a key pair in `path`, or reads the one there, and prints its public key: the line the
/// other machines put in their peers files.
fn key(action: KeyAction, path: &Path) -> gpu::Result<()> {
    let identity = match action {
        KeyAction::New => Identity::create(path)?,
        KeyAction::Show => Identity::load(path)?,
    };
    if action == KeyAction::New {
        println!(
            "wrote {}: keep it secret, it is this machine's identity",
            path.display()
        );
    }
    println!("{}", identity.public_key());
    Ok(())
}

fn print_usage() {
    println!(
        "\
usage: spikke SPACE EDGES [OUT] [--model FILE] [--setup FILE]… [--shard K/N]
                                [--network ID]
                                [--ram-budget SIZE] [--gpu-budget SIZE] [--adapter NAME]
       spikke PATH… [--ticks NUMBER] [--model FILE] [--ram-budget SIZE]
                    [--gpu-budget SIZE] [--adapter NAME] [--allow-low-disk]
                    [--input FILE] [--record FILE] [--record-outputs FILE]
                    [--record-nodes FIRST..END]
       spikke PATH --manifest FILE --identity FILE [--listen ADDRESS]
                   [--ticks NUMBER] [--model FILE] [budgets, --adapter]
                   [--input FILE] [--record FILE] [--record-outputs FILE]
                   [--record-nodes FIRST..END]
       spikke sync PATH --manifest FILE --identity FILE
       spikke digest PATH…
       spikke info
       spikke key new FILE | spikke key show FILE
       spikke monitor [PATH…] [--port NUMBER] [--dev-origin URL]
                      [--identity FILE [--listen ADDRESS] [--peers FILE] [--name NAME]]

  SPACE EDGES [OUT]  create the graph file OUT (default graph.bin) with a node at
                     every point of SPACE and EDGES edges per node, as the model
                     makes them; refuses an OUT that already exists
  PATH…              run ticks of an existing graph file, in place: in a tick every
                     node reads what it was sent in the tick before, and those
                     with something to say send along their edges; name every
                     part of a network made with --shard to run them together,
                     so that what a part sends reaches the others (a part run
                     alone loses what it sends them); Ctrl-C ends the run with
                     the tick it came in, and what was reached is written
  PATH --manifest…   run one shard as one replica of a run of several processes,
                     on one machine or many: every replica of a shard computes
                     every tick and signs a vote for its result, and a tick
                     counts when the manifest's quorum of them agree
  sync PATH          bring a shard file to where the running replicas of its
                     shard are, without computing
  digest PATH…       print the tick and a SHA-256 of the state of a network, given as
                     one file or as all its parts: the same for both, and the same
                     after the same ticks on any machine; it only reads
  info               list the WebGPU adapters
  key new FILE       make this machine's key pair in the new file FILE and print its
                     public key, for the peers files of the other machines
  key show FILE      print the public key of FILE again
  monitor [PATH…]    serve a web page on 127.0.0.1 that shows the graph files PATH…:
                     their space, and any range of nodes and edges as bytes; it
                     only reads, and prints the link to open; with --identity it
                     also shows the files of the monitors in --peers, so the parts
                     of a network on different machines appear as one

  --ticks NUMBER     how many ticks to run (default 1)
  --model FILE       the model, a WESL file: what a new node and edge hold, what a
                     node does in a tick and what an edge sends, and with a
                     learn function how its edges change (default: the built-in
                     one, leaky integrate-and-fire neurons wired at random); a
                     file runs with the model that created it
  --setup FILE       when creating: a set-up file, WESL with setupNeuron,
                     setupSynapse or both: each takes a record the model made
                     (its version byte, 0, and its info) and returns the one
                     the file gets; several are applied in the order given; a
                     tick never changes a version byte, and the model reads it
                     (context.version); the parts of a network need the same
                     set-up files
  --input FILE       signals from outside, one per line as TICK NODE CHANNEL
                     AMOUNT: added to what NODE (its index in the whole network)
                     reads on CHANNEL at tick count TICK; never kept in a file;
                     every replica of a run needs the same signals
  --record FILE      append the records of the nodes after every tick to the new
                     file FILE (a 48-byte header, then 17 bytes a node a tick)
  --record-outputs FILE
                     append the output of the nodes in every tick (what the model's
                     neuron returned, 0 for nothing) to the new file FILE: the same
                     header, then 4 bytes a node a tick
  --record-nodes FIRST..END
                     record only nodes FIRST up to END (default: all of the run)
  --manifest FILE    the run a replica is part of: its replicas (NAME SHARD
                     ADDRESS KEY), the quorum, the checkpoints, and optionally
                     retries, log and from; FILE.next, when it appears, is the
                     manifest the run goes on with from the tick of its from line
  --shard K/N        create only part K of N of the network (numbered from 0): the
                     file holds that run of nodes; default 0/1, all of it
  --network ID       the network the new file is a part of: the id printed when
                     its first part was created; default: a new network

  --ram-budget SIZE  host memory to use (default: half of the RAM)
  --gpu-budget SIZE  GPU memory per chunk (default: the GPU's largest buffer; on
                     shared memory at most a quarter of the RAM budget)
  --adapter NAME     use the adapter whose `spikke info` line contains NAME (any
                     case); default: the high-performance one
  --allow-low-disk   overwrite PATH even when the free disk space is less than its
                     size (macOS snapshots can keep the old blocks)
  --port NUMBER      monitor: the port to listen on (default: any free port)
  --dev-origin URL   monitor: also let pages of URL read the answers, for the web
                     application's development server (http://localhost:3000)
  --identity FILE    monitor, replica: this machine's key pair (see key new),
                     which it proves to the others over TLS; a replica signs its
                     votes with it
  --listen ADDRESS   monitor: accept the other machines on HOST:PORT, such as
                     0.0.0.0:7701; they must prove a key listed in --peers.
                     replica: listen there in place of its address in the manifest
  --peers FILE       monitor: the other machines, one per line as NAME ADDRESS KEY
  --name NAME        monitor: what this machine's own files are listed under
                     (default: local)

SPACE is the size of each dimension joined by 'x', as many dimensions as you
want, each at most 65536: 1000 is a line of 1000 nodes, 64x64x16 a 64 × 64 × 16
grid, 4x4x4x4x4x4x4 a space of 7 dimensions. A network has fewer than 2^64 nodes.
SIZE is bytes or a number with a K, M or G suffix (powers of 1024). A node takes
{NODE_BYTES} bytes and an edge 6 bytes plus 2 for each dimension of SPACE (8 in a line, 26 in
10 dimensions), after a 360-byte header; the file ends with the inboxes, 4 bytes
for each of the model's channels per node. Graphs that don't fit the budgets are
streamed through the GPU in chunks, from RAM or from the file; the inboxes of the
whole file stay on the GPU (twice) and come on top of the budgets."
    );
}

/// Host-side reads and writes inside a chunk go in slices of this many bytes (64 MiB), so the
/// progress bars move and Ctrl-C is noticed at least once per slice. Slices are read into and
/// written from the chunk buffers, so they cost no extra memory.
pub const IO_SLICE_BYTES: usize = 64 << 20;

/// Node and edge byte offsets of one chunk within their sections.
pub struct ChunkBytes {
    pub nodes: Range<u64>,
    pub edges: Range<u64>,
}

impl ChunkBytes {
    pub fn new(shape: Shape, chunk: &Range<u64>) -> ChunkBytes {
        let edge_bytes_per_node = shape.edges_per_node * shape.edge_bytes();
        ChunkBytes {
            nodes: chunk.start * NODE_BYTES..chunk.end * NODE_BYTES,
            edges: chunk.start * edge_bytes_per_node..chunk.end * edge_bytes_per_node,
        }
    }

    fn byte_count(&self) -> u64 {
        (self.nodes.end - self.nodes.start) + (self.edges.end - self.edges.start)
    }
}

/// How a chunk loop ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Finished,
    /// Stopped on Ctrl-C after this many chunks of the loop were done.
    Interrupted {
        chunks_done: u64,
    },
}

/// The GPU and the plan for one run.
struct Setup {
    gpu: Gpu,
    budgets: Budgets,
    plan: Plan,
    model: Model,
}

impl Setup {
    /// Picks the GPU, resolves the budgets and plans the chunks for `shape`, which `model`
    /// runs.
    fn try_new(shape: Shape, model: Model, options: &Options) -> gpu::Result<Setup> {
        let gpu = Gpu::try_new(options.adapter.as_deref())?;
        let limits = gpu.plan_limits();
        let budgets = Budgets::resolve(
            &limits,
            system::total_ram_bytes(),
            options.ram_budget,
            options.gpu_budget,
        );
        let plan = plan::plan(shape, &limits, &budgets)?;
        Ok(Setup {
            gpu,
            budgets,
            plan,
            model,
        })
    }

    /// Prints the GPU, the graph size, the model with the `tick` the network is at, and the
    /// chosen tier and chunking.
    fn print(&self, path: &Path, shape: Shape, options: &Options, tick: u64) {
        println!("Using {}", self.gpu.describe());
        print_graph(path, shape);
        print_model(shape, options, tick);
        print_plan(&self.plan, &self.budgets, shape);
    }
}

/// Prints the size of the graph in `path` and which part of which network it is.
pub fn print_graph(path: &Path, shape: Shape) {
    println!(
        "{}: {} nodes ({} space) × {} edges per node = {}",
        path.display(),
        shape.nodes,
        shape.dimensions,
        shape.edges_per_node,
        progress::human_bytes(shape.total_bytes())
    );
    if shape.shard == Shard::WHOLE {
        println!("network {:016x}", shape.network);
    } else {
        println!(
            "network {:016x}, shard {}: nodes {}..{} of {}",
            shape.network,
            shape.shard,
            shape.first_node,
            shape.first_node + shape.nodes,
            shape.dimensions.node_count()
        );
    }
}

/// Prints the model of a graph and the `tick` the network is at.
pub fn print_model(shape: Shape, options: &Options, tick: u64) {
    let model = match &options.model {
        Some(path) => path.display().to_string(),
        None => "built-in".to_string(),
    };
    println!(
        "model: {model} ({:016x}), {} inbox values per node ({} of inboxes), at tick {tick}",
        shape.model,
        shape.channels,
        progress::human_bytes(shape.inbox_section_bytes())
    );
    if shape.setup != 0 {
        println!("set-up: {:016x}", shape.setup);
    }
}

/// Prints the tier and chunking chosen for a graph within `budgets`.
pub fn print_plan(plan: &Plan, budgets: &Budgets, shape: Shape) {
    let bytes_per_node = NODE_BYTES + shape.edges_per_node * shape.edge_bytes();
    println!(
        "tier: {} (RAM budget {}, GPU budget {}), {} per chunk, {} chunks",
        plan.tier,
        progress::human_bytes(budgets.ram_bytes),
        progress::human_bytes(budgets.gpu_bytes),
        progress::human_bytes(plan.chunk_nodes * bytes_per_node),
        plan.chunk_count
    );
}

/// Converts an in-memory size; `usize` is 64 bits on every supported target.
pub fn to_usize(bytes: u64) -> usize {
    usize::try_from(bytes).expect("usize is 64 bits on supported targets")
}

pub fn to_usize_range(range: &Range<u64>) -> Range<usize> {
    to_usize(range.start)..to_usize(range.end)
}

/// Creates `out` with the given shape, every node and edge as the model makes them (spec "Run
/// flow" 1 and 2).
fn create(shape: Shape, out: &Path, options: &Options) -> gpu::Result<()> {
    let shown = out.display();
    if fs::symlink_metadata(out).is_ok() {
        return Err(format!(
            "{shown} exists; pass it alone to process it in place, or choose another name"
        )
        .into());
    }
    let folder = match out.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    if !folder.is_dir() {
        return Err(format!("{shown}: folder {} doesn't exist", folder.display()).into());
    }

    let model = Model::load_with_setups(options.model.as_deref(), &options.setups)?;
    let shape = shape
        .with_model(model.channels, model.hash)?
        .with_setup(model.setup);
    let setup = Setup::try_new(shape, model, options)?;

    let free = system::free_disk_bytes(out)?;
    if free < shape.file_len() {
        return Err(format!(
            "{shown} needs {} free; {} free on its disk",
            progress::human_bytes(shape.file_len()),
            progress::human_bytes(free)
        )
        .into());
    }

    setup.print(out, shape, options, 0);

    let interrupt = Interrupt::install()?;
    let start = Instant::now();
    let plan = &setup.plan;
    let mut processor =
        ChunkProcessor::try_new(&setup.gpu, shape, plan.chunk_nodes, &setup.model, 0)?;
    match plan.tier {
        Tier::Gpu | Tier::Ram => create_from_ram(&mut processor, shape, plan, out, &interrupt)?,
        Tier::File => create_in_file(&mut processor, shape, plan, out, &interrupt)?,
    }
    println!(
        "done: {shown} written in {}, all {} nodes created (GPU time {})",
        progress::human_duration(start.elapsed()),
        shape.nodes,
        progress::human_duration(processor.gpu_time())
    );
    Ok(())
}

/// GPU and RAM tiers: fills the sections in RAM, then writes them to a new `out`.
fn create_from_ram(
    processor: &mut ChunkProcessor,
    shape: Shape,
    plan: &Plan,
    out: &Path,
    interrupt: &Interrupt,
) -> gpu::Result<()> {
    let mut nodes = vec![0u8; to_usize(shape.node_section_bytes())];
    let mut edges = vec![0u8; to_usize(shape.edge_section_bytes())];
    let outcome = create_in_ram(processor, shape, plan, &mut nodes, &mut edges, interrupt)?;
    if outcome != Outcome::Finished {
        return Err("interrupted: nothing was written".into());
    }
    let mut file = interrupt.create_file(out, || GraphFile::create_new(out, shape))?;
    remove_on_error(out, || {
        let outcome = write_sections(
            &mut file,
            plan,
            Phase::Writing,
            &nodes,
            Some(&edges),
            interrupt,
        )?;
        if outcome != Outcome::Finished {
            return Err(format!("interrupted: {} was not created", out.display()).into());
        }
        file.sync()?;
        interrupt.complete_file(|| file.set_status(Status::Complete))
    })
}

/// File tier: creates `out` at full size and writes each chunk as the GPU fills it.
fn create_in_file(
    processor: &mut ChunkProcessor,
    shape: Shape,
    plan: &Plan,
    out: &Path,
    interrupt: &Interrupt,
) -> gpu::Result<()> {
    let mut file = interrupt.create_file(out, || GraphFile::create_new(out, shape))?;
    remove_on_error(out, || {
        let outcome = create_chunks_in_file(processor, &mut file, plan, interrupt)?;
        if outcome != Outcome::Finished {
            return Err(format!("interrupted: {} was not created", out.display()).into());
        }
        file.sync()?;
        interrupt.complete_file(|| file.set_status(Status::Complete))
    })
}

/// Runs `body`; if it fails, deletes the incomplete file at `path` before returning the error.
fn remove_on_error(path: &Path, body: impl FnOnce() -> gpu::Result<()>) -> gpu::Result<()> {
    let Err(err) = body() else {
        return Ok(());
    };
    match fs::remove_file(path) {
        Ok(()) => Err(err),
        Err(remove_err) => Err(format!(
            "{err}; removing the incomplete {} also failed: {remove_err}",
            path.display()
        )
        .into()),
    }
}

/// Runs `ticks` ticks of the existing graph file at `path` and overwrites it (spec "Run flow" 3
/// and 4).
fn run_ticks(path: &Path, ticks: u64, options: &Options) -> gpu::Result<()> {
    let shown = path.display();
    // A damaged header is reported before a missing write permission, and both before any GPU
    // work; opening for writing here leaves a read-only file untouched.
    let shape = GraphFile::check_readable(path)?;
    let mut file = GraphFile::open(path)?;
    let model = load_model_of(path, shape, options)?;
    if shape.shard != Shard::WHOLE {
        eprintln!(
            "WARNING: {shown} is part {} of a network and runs alone: what it sends to the other \
             parts is lost. Name every part to run them together.",
            shape.shard
        );
    }
    let first_tick = file.tick();
    first_tick.checked_add(ticks).ok_or_else(|| {
        format!("{shown} is at tick {first_tick}: {ticks} more don't fit the counter")
    })?;
    let setup = Setup::try_new(shape, model, options)?;
    setup.print(path, shape, options, first_tick);

    let free = system::free_disk_bytes(path)?;
    let low_disk = free < shape.file_len();
    if low_disk && !options.allow_low_disk {
        return Err(format!(
            "{shown} needs up to {} free to be overwritten safely (macOS snapshots can keep the \
             old blocks); {} free. Free up space, or pass --allow-low-disk to overwrite anyway.",
            progress::human_bytes(shape.file_len()),
            progress::human_bytes(free)
        )
        .into());
    }

    let interrupt = Interrupt::install()?;
    interrupt.note_existing_file(path);
    let start = Instant::now();
    let plan = &setup.plan;
    let mut processor = ChunkProcessor::try_new(
        &setup.gpu,
        shape,
        plan.chunk_nodes,
        &setup.model,
        first_tick,
    )?;
    // What the nodes were sent in the last tick of the run before.
    let mut inboxes = vec![0u8; to_usize(shape.inbox_section_bytes())];
    let loaded = read_slices(
        &file,
        Section::Inboxes,
        0,
        &mut inboxes,
        IO_SLICE_BYTES,
        None,
        &interrupt,
    )?;
    if loaded == Transfer::Stopped {
        return Err(format!("interrupted: {shown} unchanged").into());
    }
    let held = shape.first_node..shape.first_node + shape.nodes;
    let feeds = Feeds::open(options, shape, held, first_tick, ticks)?;
    if let Some(inputs) = &feeds.inputs {
        inputs.add_to_inboxes(first_tick, shape, &mut inboxes);
    }
    processor.set_inboxes(&inboxes)?;
    // The monitor of this machine is answered while the run holds the file.
    let adapter = setup.gpu.describe();
    let watch = Watch::open(
        path,
        shape,
        plan.tier,
        adapter,
        first_tick,
        first_tick + ticks,
    );
    let mut run = TickRun {
        processor: &mut processor,
        ticks,
        inboxes,
        feeds,
        watch: Some(&watch),
    };
    watch::serving(&[&watch], || match plan.tier {
        Tier::Gpu | Tier::Ram => {
            overwrite_from_ram(&mut run, &mut file, plan, low_disk, &interrupt)
        }
        Tier::File => {
            let steps = plan.chunk_count.saturating_mul(ticks);
            overwrite(&mut file, steps, low_disk, &interrupt, |file| {
                let outcome = tick_in_file(&mut run, file, plan, &interrupt)?;
                if outcome == Outcome::Finished {
                    run.save_state(file)?;
                }
                Ok(outcome)
            })
        }
    })?;
    run.feeds.finish()?;
    // A Ctrl-C ends the run at the end of the tick it came in.
    let done = run.ticks;
    let last_tick = first_tick + done;
    if done < ticks {
        println!("stopped by Ctrl-C after {done} of {ticks} ticks");
    }
    let ticks = done;
    println!(
        "done: {shown} overwritten in {}: {ticks} ticks, now at tick {last_tick}, all {} nodes \
         processed (GPU time {})",
        progress::human_duration(start.elapsed()),
        shape.nodes,
        progress::human_duration(processor.gpu_time())
    );
    Ok(())
}

/// Loads the model named in `options` and checks that it is the one the graph in `path`, of
/// `shape`, was created with.
pub fn load_model_of(path: &Path, shape: Shape, options: &Options) -> gpu::Result<Model> {
    let model = Model::load(options.model.as_deref())?;
    if model.hash == shape.model && model.channels == shape.channels {
        return Ok(model);
    }
    let given = match &options.model {
        Some(model) => format!("{} is another one", model.display()),
        None => "the built-in model is another one: pass its file with --model".to_string(),
    };
    Err(format!(
        "{} was created with the model {:016x} ({} inbox values per node); {given} ({:016x}, {})",
        path.display(),
        shape.model,
        shape.channels,
        model.hash,
        model.channels
    )
    .into())
}

/// One part of a network in a run of all its parts: its file, its plan and its records in RAM.
struct Part<'gpu> {
    path: PathBuf,
    file: GraphFile,
    plan: Plan,
    processor: ChunkProcessor<'gpu>,
    nodes: Vec<u8>,
    /// Shared with the monitor's side of the run (`watch.rs`) when the part is held in RAM.
    edges: Arc<Vec<u8>>,
    /// Room for the outputs of a tick: of the part when it is held in RAM, of a chunk when it
    /// is in its file and they are recorded.
    outputs: Option<Vec<u8>>,
    resident: Resident,
    low_disk: bool,
    /// Whether the part stays in its file (the `file` tier): `nodes` and `edges` then hold
    /// one chunk at a time.
    in_file: bool,
}

/// Checks that `files` are all the parts of one network, at the same tick, and returns them in
/// shard order.
fn check_parts(mut files: Vec<(PathBuf, GraphFile)>) -> gpu::Result<Vec<(PathBuf, GraphFile)>> {
    files.sort_by_key(|(_, file)| file.shape().shard.index());
    let (first_path, first) = &files[0];
    let (first_shown, shape, tick) = (first_path.display(), first.shape(), first.tick());
    for (path, file) in &files[1..] {
        let (shown, other) = (path.display(), file.shape());
        if other.network != shape.network {
            return Err(format!(
                "{first_shown} and {shown} are parts of different networks ({:016x} and {:016x})",
                shape.network, other.network
            )
            .into());
        }
        let same = other.dimensions == shape.dimensions
            && other.edges_per_node == shape.edges_per_node
            && other.shard.count() == shape.shard.count()
            && other.channels == shape.channels
            && other.model == shape.model
            && other.setup == shape.setup;
        if !same {
            return Err(format!(
                "{first_shown} and {shown} have the same network id but differ in space, edges \
                 per node, number of parts, model or set-up files: they aren't parts of one \
                 network"
            )
            .into());
        }
        if file.tick() != tick {
            return Err(format!(
                "{first_shown} is at tick {tick} and {shown} at tick {}: the parts of a network \
                 run together from the same tick (an interrupted run can leave them apart)",
                file.tick()
            )
            .into());
        }
    }
    for pair in files.windows(2) {
        if pair[0].1.shape().shard == pair[1].1.shape().shard {
            return Err(format!(
                "{} and {} are the same part, {}",
                pair[0].0.display(),
                pair[1].0.display(),
                pair[0].1.shape().shard
            )
            .into());
        }
    }
    let count = shape.shard.count() as usize;
    if files.len() != count {
        let present: Vec<u32> = files
            .iter()
            .map(|(_, file)| file.shape().shard.index())
            .collect();
        let missing: Vec<String> = (0..shape.shard.count())
            .filter(|index| !present.contains(index))
            .map(|index| index.to_string())
            .collect();
        return Err(format!(
            "network {:016x} has {count} parts and {} were named; missing: part {}. Every part \
             takes part in a tick, because what one sends another reads",
            shape.network,
            files.len(),
            missing.join(", ")
        )
        .into());
    }
    Ok(files)
}

/// Sums what the parts sent each other in a tick into what each part receives: for part `k`,
/// one record per node and channel that was sent anything, in the order of the node's index
/// and then the channel. The sums and the order don't depend on the order the signals were
/// sent in, so the same tick always gives the same records.
fn route(sent: &[Sent], shapes: &[Shape]) -> gpu::Result<Vec<Vec<Incoming>>> {
    let mut sums: Vec<BTreeMap<(u32, u32), i32>> = vec![BTreeMap::new(); shapes.len()];
    for signal in sent {
        // Parts are in shard order and cover the space: the receiver's part is the last one
        // that starts at or before it.
        let part = shapes.partition_point(|shape| shape.first_node <= signal.to) - 1;
        let node = signal.to - shapes[part].first_node;
        if node >= shapes[part].nodes {
            return Err(format!("a signal to node {} belongs to no part", signal.to).into());
        }
        let sum = sums[part].entry((node as u32, signal.channel)).or_insert(0);
        *sum = sum.wrapping_add(signal.amount);
    }
    Ok(sums
        .into_iter()
        .map(|sums| {
            sums.into_iter()
                .map(|((node, channel), amount)| Incoming {
                    node,
                    channel,
                    amount,
                })
                .collect()
        })
        .collect())
}

/// Runs `ticks` ticks of a network whose parts are the files `paths`, together: in every tick
/// each part runs, what the parts sent each other is delivered, and only then does the tick end,
/// so a signal reaches a neuron of another part in the same tick it would within one file. A
/// part that fits its share of the budgets is held in RAM: its file is read until every tick
/// has run, then overwritten. A part that doesn't stays in its file (the `file` tier) and is
/// changed by every tick, so it is marked "being written" from the first tick to the end.
fn run_shards(paths: &[PathBuf], ticks: u64, options: &Options) -> gpu::Result<()> {
    let mut files: Vec<(PathBuf, GraphFile)> = Vec::new();
    let mut seen: Vec<PathBuf> = Vec::new();
    for path in paths {
        // The same file under two names would be locked against itself.
        let real = fs::canonicalize(path).unwrap_or_else(|_| path.clone());
        if seen.contains(&real) {
            return Err(format!("{} is named twice", path.display()).into());
        }
        seen.push(real);
        // A damaged header is reported before a missing write permission.
        GraphFile::check_readable(path)?;
        files.push((path.clone(), GraphFile::open(path)?));
    }
    let files = check_parts(files)?;
    let shapes: Vec<Shape> = files.iter().map(|(_, file)| file.shape()).collect();
    let first_tick = files[0].1.tick();
    first_tick
        .checked_add(ticks)
        .ok_or_else(|| format!("at tick {first_tick}, {ticks} more don't fit the counter"))?;
    let model = load_model_of(&files[0].0, shapes[0], options)?;

    let gpu = Gpu::try_new(options.adapter.as_deref())?;
    let limits = gpu.plan_limits();
    let whole = Budgets::resolve(
        &limits,
        system::total_ram_bytes(),
        options.ram_budget,
        options.gpu_budget,
    );
    // The parts are on the GPU and in RAM at the same time: each gets its share.
    let share = files.len() as u64;
    let budgets = Budgets {
        gpu_bytes: whole.gpu_bytes / share,
        ram_bytes: whole.ram_bytes / share,
    };
    println!("Using {}", gpu.describe());
    print_model(shapes[0], options, first_tick);

    let interrupt = Interrupt::install()?;
    let start = Instant::now();
    let network = 0..shapes[0].dimensions.node_count();
    let feeds = Feeds::open(options, shapes[0], network, first_tick, ticks)?;
    let mut parts: Vec<Part> = Vec::new();
    let mut watches: Vec<Watch> = Vec::new();
    for (path, file) in files {
        let shape = file.shape();
        let shown = path.display();
        let plan = plan::plan(shape, &limits, &budgets)?;
        print_graph(&path, shape);
        print_plan(&plan, &budgets, shape);
        // A part that doesn't fit its share of the RAM stays in its file, like a file run alone.
        let in_file = plan.tier == Tier::File;
        let free = system::free_disk_bytes(&path)?;
        let low_disk = free < shape.file_len();
        if low_disk && !options.allow_low_disk {
            return Err(format!(
                "{shown} needs up to {} free to be overwritten safely (macOS snapshots can keep \
                 the old blocks); {} free. Free up space, or pass --allow-low-disk to overwrite \
                 anyway.",
                progress::human_bytes(shape.file_len()),
                progress::human_bytes(free)
            )
            .into());
        }
        let mut processor =
            ChunkProcessor::try_new(&gpu, shape, plan.chunk_nodes, &model, first_tick)?;
        let mut nodes: Vec<u8> = Vec::new();
        let mut edges: Vec<u8> = Vec::new();
        let mut inboxes = vec![0u8; to_usize(shape.inbox_section_bytes())];
        let loaded = read_slices(
            &file,
            Section::Inboxes,
            0,
            &mut inboxes,
            IO_SLICE_BYTES,
            None,
            &interrupt,
        )?;
        let mut stopped = loaded == Transfer::Stopped;
        if !stopped && !in_file {
            nodes = vec![0u8; to_usize(shape.node_section_bytes())];
            edges = vec![0u8; to_usize(shape.edge_section_bytes())];
            let loaded = load_sections(&file, &plan, &mut nodes, &mut edges, &interrupt)?;
            stopped = loaded != Outcome::Finished;
        }
        if stopped {
            return Err("interrupted: every file unchanged".into());
        }
        if let Some(inputs) = &feeds.inputs {
            inputs.add_to_inboxes(first_tick, shape, &mut inboxes);
        }
        processor.set_inboxes(&inboxes)?;
        let resident = if in_file {
            Resident::NONE
        } else {
            Resident::start(&mut processor, &plan, &nodes, &edges)?
        };
        let watch = Watch::open(
            &path,
            shape,
            plan.tier,
            gpu.describe(),
            first_tick,
            first_tick + ticks,
        );
        let edges = Arc::new(edges);
        let outputs = if in_file {
            feeds.output_room(0)
        } else {
            // The monitor reads the edges from here, unless the model changes them.
            if !model.learns {
                watch.set_edges(Some(Arc::clone(&edges)));
            }
            Some(vec![0u8; to_usize(shape.nodes * OUTPUT_BYTES)])
        };
        watches.push(watch);
        parts.push(Part {
            path,
            file,
            plan,
            processor,
            nodes,
            edges,
            outputs,
            resident,
            low_disk,
            in_file,
        });
    }
    let watching: Vec<&Watch> = watches.iter().collect();
    watch::serving(&watching, || {
        finish_shards(ShardRun {
            parts,
            shapes: &shapes,
            watches: &watches,
            feeds,
            asked: ticks,
            first_tick,
            interrupt: &interrupt,
            start,
        })
    })
}

/// The parts of a network loaded for a run together, and what the run was asked.
struct ShardRun<'run, 'gpu> {
    parts: Vec<Part<'gpu>>,
    shapes: &'run [Shape],
    /// The monitor's side of each part, in the order of `parts`.
    watches: &'run [Watch],
    feeds: Feeds,
    asked: u64,
    first_tick: u64,
    interrupt: &'run Interrupt,
    start: Instant,
}

/// Runs the ticks of loaded parts and writes their files.
fn finish_shards(run: ShardRun) -> gpu::Result<()> {
    let ShardRun {
        mut parts,
        shapes,
        watches,
        mut feeds,
        asked: ticks,
        first_tick,
        interrupt,
        start,
    } = run;

    // A part in the file tier is changed by every tick, so it is marked before the first one
    // and is whole again only at the end.
    let streamed: Vec<String> = parts
        .iter()
        .filter(|part| part.in_file)
        .map(|part| part.path.display().to_string())
        .collect();
    if !streamed.is_empty() {
        if interrupt.is_set() {
            return Err("interrupted: every file unchanged".into());
        }
        eprintln!(
            "WARNING: {} now being overwritten, tick by tick (the file tier). One Ctrl-C ends the \
             run with the tick it came in; anything else (a second Ctrl-C, crash, power loss) \
             leaves them corrupted.",
            streamed.join(", ")
        );
        for part in parts.iter_mut().filter(|part| part.in_file) {
            let file = &mut part.file;
            interrupt.start_overwrite_of(&part.path, || file.set_status(Status::Writing))?;
        }
    }
    let corrupted = |err: Box<dyn Error>| -> Box<dyn Error> {
        if streamed.is_empty() {
            err
        } else {
            format!("{err}; corrupted: {}", streamed.join(", ")).into()
        }
    };
    let asked = ticks;
    let (ticks, exchanged) =
        tick_parts(&mut parts, shapes, watches, &mut feeds, asked, interrupt).map_err(corrupted)?;
    for (part, watch) in parts.iter().zip(watches) {
        watch.set_edges(None);
        watch.at(part.processor.tick(), RunPhase::Writing);
    }
    feeds.finish().map_err(corrupted)?;
    if ticks < asked {
        println!("stopped by Ctrl-C after {ticks} of {asked} ticks");
    }
    let last_tick = first_tick + ticks;

    let mut gpu_time = Duration::ZERO;
    for part in &mut parts {
        let resident = mem::replace(&mut part.resident, Resident::NONE);
        resident
            .finish(&part.processor, &mut part.nodes)
            .map_err(corrupted)?;
        if !part.in_file {
            finish_edges(&part.processor, &part.plan, &mut part.edges).map_err(corrupted)?;
        }
        gpu_time += part.processor.gpu_time();
    }
    // The parts in the file tier hold their nodes already: the inboxes and the tick count make
    // them whole.
    for part in parts.iter_mut().filter(|part| part.in_file) {
        let shape = part.file.shape();
        let mut run = TickRun {
            processor: &mut part.processor,
            ticks,
            inboxes: vec![0u8; to_usize(shape.inbox_section_bytes())],
            feeds: Feeds::default(),
            watch: None,
        };
        let file = &mut part.file;
        run.save_state(file).map_err(corrupted)?;
        file.sync().map_err(corrupted)?;
        interrupt
            .complete_file_of(&part.path, || file.set_status(Status::Complete))
            .map_err(corrupted)?;
    }
    // From here the files of the parts held in RAM change, one after the other. A run
    // interrupted between two of them leaves the parts at different ticks, which the next run
    // refuses.
    for part in parts.iter_mut().filter(|part| !part.in_file) {
        interrupt.note_existing_file(&part.path);
        let shape = part.file.shape();
        let mut run = TickRun {
            processor: &mut part.processor,
            ticks,
            inboxes: vec![0u8; to_usize(shape.inbox_section_bytes())],
            feeds: Feeds::default(),
            watch: None,
        };
        let (plan, nodes) = (&part.plan, &part.nodes);
        // The edges are written back when the model learns.
        let edges = run.processor.learns().then_some(&part.edges[..]);
        let steps = plan.chunk_count;
        overwrite(&mut part.file, steps, part.low_disk, interrupt, |file| {
            let outcome = write_sections(file, plan, Phase::Overwriting, nodes, edges, interrupt)?;
            if outcome == Outcome::Finished {
                run.save_state(file)?;
            }
            Ok(outcome)
        })?;
    }
    println!(
        "done: {} parts overwritten in {}: {ticks} ticks, now at tick {last_tick}, {exchanged} \
         signals between parts, all {} nodes processed (GPU time {})",
        parts.len(),
        progress::human_duration(start.elapsed()),
        shapes.iter().map(|shape| shape.nodes).sum::<u64>(),
        progress::human_duration(gpu_time)
    );
    Ok(())
}

/// Runs up to `asked` ticks of the parts of a network, with the barrier after each: every part
/// has run the tick before any of them is given what the others sent. A Ctrl-C ends the run at
/// a barrier, where every part is at the same tick. Returns the ticks that ran and the signals
/// that went between parts.
fn tick_parts(
    parts: &mut [Part],
    shapes: &[Shape],
    watches: &[Watch],
    feeds: &mut Feeds,
    asked: u64,
    interrupt: &Interrupt,
) -> gpu::Result<(u64, u64)> {
    let first_tick = parts[0].processor.tick();
    let bytes_per_tick: u64 = shapes.iter().map(Shape::total_bytes).sum();
    let bar = Progress::start(Phase::Processing, bytes_per_tick.saturating_mul(asked));
    let mut exchanged = 0u64;
    let mut ticks = 0u64;
    let recording = feeds.outputs.is_some();
    for (part, watch) in parts.iter_mut().zip(watches) {
        if !part.in_file {
            let (processor, plan) = (&part.processor, &part.plan);
            show(
                Some(watch),
                processor,
                plan,
                &mut part.nodes,
                &mut part.edges,
                None,
            )?;
        }
    }
    while ticks < asked {
        let mut sent: Vec<Sent> = Vec::new();
        let mut kept: Vec<bool> = Vec::new();
        // The parts are in the order of their nodes, and so are the frames of a recording.
        for ((part, &shape), watch) in parts.iter_mut().zip(shapes).zip(watches) {
            if part.in_file {
                tick_part_in_file(part, shape, feeds, &bar, interrupt)?;
                kept.push(false);
            } else {
                // The outputs are read back for a recording, or while the monitor looks.
                let keep = recording || watch.is_watched();
                kept.push(keep);
                let room = if keep {
                    part.outputs.as_deref_mut()
                } else {
                    None
                };
                tick_once_in_ram(
                    &mut part.processor,
                    &part.plan,
                    &mut part.nodes,
                    &mut part.edges,
                    room,
                    &bar,
                    interrupt,
                )?;
                if let Some(recorder) = &mut feeds.recorder {
                    if part.plan.chunk_count == 1 {
                        part.processor.read_nodes(&mut part.nodes)?;
                    }
                    recorder.records(shape.first_node, &part.nodes)?;
                }
                if let (Some(recorder), Some(outputs)) = (&mut feeds.outputs, &part.outputs) {
                    recorder.records(shape.first_node, outputs)?;
                }
            }
            sent.append(&mut part.processor.take_sent());
        }
        if let Some(recorder) = &mut feeds.recorder {
            recorder.end_tick()?;
        }
        if let Some(recorder) = &mut feeds.outputs {
            recorder.end_tick()?;
        }
        ticks += 1;
        // A Ctrl-C ends the run at a barrier, where every part is at the same tick.
        let stop = interrupt.take_stop();
        // The barrier: every part has run the tick, and nothing of it is read before every
        // part has what the others sent it.
        exchanged += sent.len() as u64;
        for ((part, incoming), &shape) in parts.iter_mut().zip(route(&sent, shapes)?).zip(shapes) {
            part.processor.deliver(&incoming)?;
            if !stop && ticks < asked {
                feeds.deliver_next(&mut part.processor, shape)?;
            }
            part.processor.end_tick()?;
        }
        for ((part, watch), &kept) in parts.iter_mut().zip(watches).zip(&kept) {
            if part.in_file {
                watch.at(part.processor.tick(), RunPhase::Computing);
                continue;
            }
            let last = if kept || part.plan.chunk_count == 1 {
                part.outputs.as_deref_mut()
            } else {
                None
            };
            let (processor, plan) = (&part.processor, &part.plan);
            show(
                Some(watch),
                processor,
                plan,
                &mut part.nodes,
                &mut part.edges,
                last,
            )?;
        }
        if stop {
            announce_stop(first_tick + ticks);
            break;
        }
    }
    bar.finish();
    Ok((ticks, exchanged))
}

/// Runs the current tick over a part that stays in its file: each chunk is read, run and its
/// nodes written back. A Ctrl-C doesn't stop it: the file is whole only between two ticks.
fn tick_part_in_file(
    part: &mut Part,
    shape: Shape,
    feeds: &mut Feeds,
    bar: &Progress,
    interrupt: &Interrupt,
) -> gpu::Result<()> {
    let never = Interrupt::without_handler();
    for chunk in part.plan.chunks(shape) {
        let bytes = ChunkBytes::new(shape, &chunk);
        let edges = Arc::get_mut(&mut part.edges)
            .expect("a part in the file tier shares its chunk with nobody");
        part.nodes.resize(to_usize_range(&bytes.nodes).len(), 0);
        edges.resize(to_usize_range(&bytes.edges).len(), 0);
        read_chunk(&part.file, &bytes, &mut part.nodes, edges, None, &never)?;
        part.processor
            .tick_chunk_learning(chunk.start, &mut part.nodes, edges)?;
        let learned = part.processor.learns().then_some(&edges[..]);
        write_chunk(&mut part.file, &bytes, &part.nodes, learned, bar, &never)?;
        if learned.is_none() {
            bar.advance(edges.len() as u64);
        }
        if let Some(recorder) = &mut feeds.recorder {
            recorder.records(shape.first_node + chunk.start, &part.nodes)?;
        }
        if let (Some(recorder), Some(outputs)) = (&mut feeds.outputs, &mut part.outputs) {
            outputs.resize(to_usize((chunk.end - chunk.start) * OUTPUT_BYTES), 0);
            part.processor.read_outputs(outputs)?;
            recorder.records(shape.first_node + chunk.start, outputs)?;
        }
        interrupt.chunk_done();
    }
    Ok(())
}

/// The ticks of one run: the processor, with the inboxes of the whole file on the GPU, how many
/// ticks to run, and room for the inboxes when they come back.
struct TickRun<'run, 'gpu> {
    processor: &'run mut ChunkProcessor<'gpu>,
    ticks: u64,
    inboxes: Vec<u8>,
    feeds: Feeds,
    /// What the monitor is shown of the run, when it is the run of one file.
    watch: Option<&'run Watch>,
}

/// What a run takes from outside and gives besides its files: `--input`, `--record` and
/// `--record-outputs`.
#[derive(Default)]
struct Feeds {
    inputs: Option<Inputs>,
    recorder: Option<Recorder>,
    /// The recording of the outputs.
    outputs: Option<Recorder>,
}

impl Feeds {
    /// Reads the input file and creates the recording that `options` name, for a run from
    /// tick count `first_tick` of the nodes `held` of the network of `shape`.
    fn open(
        options: &Options,
        shape: Shape,
        held: Range<u64>,
        first_tick: u64,
        ticks: u64,
    ) -> gpu::Result<Feeds> {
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
        })
    }

    /// Room for the outputs of `nodes` nodes in a tick, if they are recorded.
    fn output_room(&self, nodes: u64) -> Option<Vec<u8>> {
        self.outputs
            .as_ref()
            .map(|_| vec![0u8; to_usize(nodes * OUTPUT_BYTES)])
    }

    /// Adds what the nodes of `processor`'s file read from outside in the tick after the one
    /// that is about to end. Not after the last tick of a run: a file never holds an input.
    fn deliver_next(&self, processor: &mut ChunkProcessor, shape: Shape) -> gpu::Result<()> {
        if let Some(inputs) = &self.inputs {
            processor.deliver(&inputs.incoming(processor.tick() + 1, shape))?;
        }
        Ok(())
    }

    /// Ends the recording, if there is one, and says what it holds.
    fn finish(&mut self) -> gpu::Result<()> {
        if let Some(recorder) = self.recorder.take() {
            println!("recorded {} tick(s)", recorder.finish()?);
        }
        if let Some(recorder) = self.outputs.take() {
            println!("recorded the outputs of {} tick(s)", recorder.finish()?);
        }
        Ok(())
    }
}

impl TickRun<'_, '_> {
    /// Writes what the node records don't hold of the network's state after the last tick: the
    /// inboxes and the tick count. Not stopped by Ctrl-C: the nodes are already written.
    fn save_state(&mut self, file: &mut GraphFile) -> gpu::Result<()> {
        self.processor.read_inboxes(&mut self.inboxes)?;
        let mut at = 0u64;
        for slice in self.inboxes.chunks(IO_SLICE_BYTES) {
            file.write_at(Section::Inboxes, at, slice)?;
            at += slice.len() as u64;
        }
        file.set_tick(self.processor.tick())
    }
}

/// GPU and RAM tiers: loads both sections and runs the ticks in RAM, then writes the nodes and
/// the inboxes back over `file`. Until every tick has run the file is only read.
fn overwrite_from_ram(
    run: &mut TickRun,
    file: &mut GraphFile,
    plan: &Plan,
    low_disk: bool,
    interrupt: &Interrupt,
) -> gpu::Result<()> {
    let shape = file.shape();
    let mut nodes = vec![0u8; to_usize(shape.node_section_bytes())];
    let mut edges = vec![0u8; to_usize(shape.edge_section_bytes())];
    if load_sections(file, plan, &mut nodes, &mut edges, interrupt)? != Outcome::Finished {
        return Err(format!("interrupted: {} unchanged", file.path().display()).into());
    }
    // Unless the model learns, a tick doesn't change the edges: the monitor reads them from
    // here while the ticks run, and they aren't written again.
    let learns = run.processor.learns();
    let mut edges = Arc::new(edges);
    if let (Some(watch), false) = (run.watch, learns) {
        watch.set_edges(Some(Arc::clone(&edges)));
    }
    tick_in_ram(run, shape, plan, &mut nodes, &mut edges, interrupt)?;
    if let Some(watch) = run.watch {
        watch.set_edges(None);
        watch.at(run.processor.tick(), RunPhase::Writing);
    }
    let edges = learns.then_some(edges);
    overwrite(file, plan.chunk_count, low_disk, interrupt, |file| {
        let edges = edges.as_ref().map(|edges| &edges[..]);
        let outcome = write_sections(file, plan, Phase::Overwriting, &nodes, edges, interrupt)?;
        if outcome == Outcome::Finished {
            run.save_state(file)?;
        }
        Ok(outcome)
    })
}

/// Prints the overwrite warning, marks `file` as being written, runs `write` (the chunk loop
/// that writes over it), then syncs and marks it complete.
///
/// A Ctrl-C before the status changes leaves the file unchanged. After that, an interrupt before
/// the last chunk is written, or an error, leaves the status at "being written", so the file is
/// refused from then on, and the error says it is corrupted. Once every chunk is written, a Ctrl-C
/// no longer stops the run: it syncs and marks the file complete. `steps` is how many chunk
/// steps `write` takes, for the message of an interrupted run.
fn overwrite(
    file: &mut GraphFile,
    steps: u64,
    low_disk: bool,
    interrupt: &Interrupt,
    write: impl FnOnce(&mut GraphFile) -> gpu::Result<Outcome>,
) -> gpu::Result<()> {
    let shown = file.path().display().to_string();
    if interrupt.is_set() {
        return Err(format!("interrupted: {shown} unchanged").into());
    }
    let mut warning = format!(
        "WARNING: {shown} is now being overwritten. Interrupting (Ctrl-C, crash, power loss) \
         leaves it corrupted."
    );
    if low_disk {
        warning.push_str(" The disk may also fill up before it finishes.");
    }
    eprintln!("{warning}");
    // A Ctrl-C while the warning was printed still leaves the file untouched.
    if interrupt.is_set() {
        return Err(format!("interrupted: {shown} unchanged").into());
    }

    interrupt.start_overwrite(|| {
        file.set_status(Status::Writing).map_err(|err| {
            // The status may have reached the disk even if the sync failed.
            format!("{err}; {shown} may now be refused as interrupted (its data is unchanged)")
                .into()
        })
    })?;
    let corrupted = |err: Box<dyn Error>| format!("{err}; {shown} is corrupted");
    let outcome = write(file).map_err(corrupted)?;
    if let Outcome::Interrupted { chunks_done } = outcome {
        return Err(format!(
            "interrupted: {shown} is corrupted ({chunks_done} of {steps} chunks done)"
        )
        .into());
    }
    file.sync().map_err(corrupted)?;
    interrupt
        .complete_file(|| file.set_status(Status::Complete))
        .map_err(corrupted)?;
    Ok(())
}

/// Reads both sections of `file` into `nodes` and `edges` chunk by chunk, with a `loading` bar
/// that moves per slice, stopping between slices on Ctrl-C.
pub fn load_sections(
    file: &GraphFile,
    plan: &Plan,
    nodes: &mut [u8],
    edges: &mut [u8],
    interrupt: &Interrupt,
) -> gpu::Result<Outcome> {
    let shape = file.shape();
    let bar = Progress::start(Phase::Loading, shape.total_bytes());
    for (done, chunk) in (0..).zip(plan.chunks(shape)) {
        let bytes = ChunkBytes::new(shape, &chunk);
        let transfer = read_chunk(
            file,
            &bytes,
            &mut nodes[to_usize_range(&bytes.nodes)],
            &mut edges[to_usize_range(&bytes.edges)],
            Some(&bar),
            interrupt,
        )?;
        if transfer == Transfer::Stopped {
            return Ok(Outcome::Interrupted { chunks_done: done });
        }
    }
    bar.finish();
    Ok(Outcome::Finished)
}

/// Fills every chunk of sections held in RAM with new records, with a `processing` bar.
fn create_in_ram(
    processor: &mut ChunkProcessor,
    shape: Shape,
    plan: &Plan,
    nodes: &mut [u8],
    edges: &mut [u8],
    interrupt: &Interrupt,
) -> gpu::Result<Outcome> {
    let bar = Progress::start(Phase::Processing, shape.total_bytes());
    for (done, chunk) in (1..).zip(plan.chunks(shape)) {
        let bytes = ChunkBytes::new(shape, &chunk);
        processor.create(
            chunk.start,
            &mut nodes[to_usize_range(&bytes.nodes)],
            &mut edges[to_usize_range(&bytes.edges)],
        )?;
        bar.advance(bytes.byte_count());
        interrupt.chunk_done();
        if interrupt.is_set() {
            return Ok(Outcome::Interrupted { chunks_done: done });
        }
    }
    bar.finish();
    Ok(Outcome::Finished)
}

/// A graph that is one chunk stays on the GPU from the first tick of a run to the last: this is
/// its upload before the first tick and its read-back after the last. A graph of several chunks
/// is streamed through the GPU in every tick, and needs neither.
struct Resident {
    /// Whether the graph is one chunk, uploaded before the first tick.
    on_gpu: bool,
}

impl Resident {
    /// A graph that is streamed, or not started yet.
    const NONE: Resident = Resident { on_gpu: false };

    fn start(
        processor: &mut ChunkProcessor,
        plan: &Plan,
        nodes: &[u8],
        edges: &[u8],
    ) -> gpu::Result<Resident> {
        if plan.chunk_count != 1 {
            return Ok(Resident::NONE);
        }
        processor.upload(0, nodes, edges)?;
        Ok(Resident { on_gpu: true })
    }

    /// Copies the nodes back after the last tick.
    fn finish(self, processor: &ChunkProcessor, nodes: &mut [u8]) -> gpu::Result<()> {
        if !self.on_gpu {
            return Ok(());
        }
        processor.read_nodes(nodes)
    }
}

/// Runs the current tick over sections held in RAM (see [`Resident`]), advancing `bar`. It
/// doesn't end the tick: the caller does, once every signal of the tick is where it belongs.
/// `outputs`, when given, gets the output of every node of the file in this tick.
/// A Ctrl-C doesn't stop it: half a tick is of no use, and no file is touched here.
fn tick_once_in_ram(
    processor: &mut ChunkProcessor,
    plan: &Plan,
    nodes: &mut [u8],
    edges: &mut Arc<Vec<u8>>,
    mut outputs: Option<&mut [u8]>,
    bar: &Progress,
    interrupt: &Interrupt,
) -> gpu::Result<()> {
    let shape = processor.shape();
    if plan.chunk_count == 1 {
        processor.run_tick()?;
        if let Some(outputs) = outputs {
            processor.read_outputs(outputs)?;
        }
        bar.advance(shape.total_bytes());
        interrupt.chunk_done();
        return Ok(());
    }
    for chunk in plan.chunks(shape) {
        let bytes = ChunkBytes::new(shape, &chunk);
        let nodes = &mut nodes[to_usize_range(&bytes.nodes)];
        let range = to_usize_range(&bytes.edges);
        if processor.learns() {
            processor.tick_chunk_learning(chunk.start, nodes, &mut own(edges)[range])?;
        } else {
            processor.tick_chunk(chunk.start, nodes, &edges[range])?;
        }
        if let Some(outputs) = &mut outputs {
            let room = to_usize(chunk.start * OUTPUT_BYTES)..to_usize(chunk.end * OUTPUT_BYTES);
            processor.read_outputs(&mut outputs[room])?;
        }
        bar.advance(bytes.byte_count());
        interrupt.chunk_done();
    }
    Ok(())
}

/// The edges of a file held in RAM, to change them: a model that learns shares them with
/// nobody (the monitor gets a copy, see [`show`]).
fn own(edges: &mut Arc<Vec<u8>>) -> &mut Vec<u8> {
    Arc::get_mut(edges).expect("the edges of a model that learns are shared with nobody")
}

/// After the last tick of sections held in RAM: copies back the edges of a model that learns
/// when the file is one chunk, which stays on the GPU through the run.
fn finish_edges(
    processor: &ChunkProcessor,
    plan: &Plan,
    edges: &mut Arc<Vec<u8>>,
) -> gpu::Result<()> {
    if processor.learns() && plan.chunk_count == 1 {
        processor.read_edges(own(edges))?;
    }
    Ok(())
}

/// Between two ticks of sections held in RAM: makes the view of the file for the monitor, if
/// it asked for one (see `watch.rs`). `outputs` is room for the outputs of the tick before, if
/// they were kept: in `outputs` itself, or for a file of one chunk on the GPU.
fn show(
    watch: Option<&Watch>,
    processor: &ChunkProcessor,
    plan: &Plan,
    nodes: &mut [u8],
    edges: &mut Arc<Vec<u8>>,
    outputs: Option<&mut [u8]>,
) -> gpu::Result<()> {
    let Some(watch) = watch else {
        return Ok(());
    };
    let tick = processor.tick();
    watch.at(tick, RunPhase::Computing);
    watch.between_ticks(tick, || {
        let resident = plan.chunk_count == 1;
        if resident {
            processor.read_nodes(nodes)?;
        }
        let outputs = match outputs {
            Some(outputs) => {
                if resident {
                    processor.read_outputs(outputs)?;
                }
                Some(outputs.to_vec())
            }
            None => None,
        };
        // The edges of a model that learns change with every tick, like the nodes.
        let edges = if processor.learns() {
            if resident {
                processor.read_edges(own(edges))?;
            }
            Some(edges.to_vec())
        } else {
            None
        };
        let mut inboxes = vec![0u8; to_usize(processor.shape().inbox_section_bytes())];
        processor.read_inboxes(&mut inboxes)?;
        Ok(View {
            tick,
            nodes: nodes.to_vec(),
            edges,
            inboxes,
            outputs,
        })
    })
}

/// What a run says when a Ctrl-C ends it at the end of a tick.
fn announce_stop(tick: u64) {
    eprintln!("Ctrl-C: the run ends with tick {tick}, and what it reached is written");
}

/// Runs the ticks over sections held in RAM, with a `processing` bar. A Ctrl-C ends the run
/// at the end of the tick it came in: `run.ticks` becomes the ticks that ran.
fn tick_in_ram(
    run: &mut TickRun,
    shape: Shape,
    plan: &Plan,
    nodes: &mut [u8],
    edges: &mut Arc<Vec<u8>>,
    interrupt: &Interrupt,
) -> gpu::Result<()> {
    let processor = &mut *run.processor;
    let bar = Progress::start(
        Phase::Processing,
        shape.total_bytes().saturating_mul(run.ticks),
    );
    let resident = Resident::start(processor, plan, nodes, edges)?;
    let recording = run.feeds.outputs.is_some();
    let mut outputs = match (run.feeds.output_room(shape.nodes), run.watch) {
        (None, Some(_)) => Some(vec![0u8; to_usize(shape.nodes * OUTPUT_BYTES)]),
        (room, _) => room,
    };
    show(run.watch, processor, plan, nodes, edges, None)?;
    let mut done = 0u64;
    while done < run.ticks {
        // The outputs of a tick are read back for a recording, or while the monitor looks.
        let kept = recording || run.watch.is_some_and(Watch::is_watched);
        let room = if kept { outputs.as_deref_mut() } else { None };
        tick_once_in_ram(processor, plan, nodes, edges, room, &bar, interrupt)?;
        // A part run alone: what it sends to the others has nowhere to go.
        drop(processor.take_sent());
        if let Some(recorder) = &mut run.feeds.recorder {
            if plan.chunk_count == 1 {
                processor.read_nodes(nodes)?;
            }
            recorder.records(shape.first_node, nodes)?;
            recorder.end_tick()?;
        }
        if let (Some(recorder), Some(outputs)) = (&mut run.feeds.outputs, &outputs) {
            recorder.records(shape.first_node, outputs)?;
            recorder.end_tick()?;
        }
        done += 1;
        let stop = interrupt.take_stop();
        if !stop && done < run.ticks {
            run.feeds.deliver_next(processor, shape)?;
        }
        processor.end_tick()?;
        // One chunk leaves its outputs on the GPU, where a view finds them.
        let last = if kept || plan.chunk_count == 1 {
            outputs.as_deref_mut()
        } else {
            None
        };
        show(run.watch, processor, plan, nodes, edges, last)?;
        if stop {
            announce_stop(processor.tick());
            break;
        }
    }
    run.ticks = done;
    resident.finish(processor, nodes)?;
    finish_edges(processor, plan, edges)?;
    bar.finish();
    Ok(())
}

/// Writes the node section, and the edge section when `edges` is given, to `file` chunk by
/// chunk, with a bar for `phase` that moves per slice. On Ctrl-C it stops before the next slice;
/// once the last slice is written it finishes, so a Ctrl-C at the very end doesn't discard a
/// complete file.
fn write_sections(
    file: &mut GraphFile,
    plan: &Plan,
    phase: Phase,
    nodes: &[u8],
    edges: Option<&[u8]>,
    interrupt: &Interrupt,
) -> gpu::Result<Outcome> {
    let shape = file.shape();
    let total = match edges {
        Some(_) => shape.total_bytes(),
        None => shape.node_section_bytes(),
    };
    let bar = Progress::start(phase, total);
    for (done, chunk) in (0..).zip(plan.chunks(shape)) {
        let bytes = ChunkBytes::new(shape, &chunk);
        let transfer = write_chunk(
            file,
            &bytes,
            &nodes[to_usize_range(&bytes.nodes)],
            edges.map(|edges| &edges[to_usize_range(&bytes.edges)]),
            &bar,
            interrupt,
        )?;
        if transfer == Transfer::Stopped {
            return Ok(Outcome::Interrupted { chunks_done: done });
        }
        interrupt.chunk_done();
    }
    bar.finish();
    Ok(Outcome::Finished)
}

/// Fills and writes every chunk of the new `file`, with one bar counting bytes written per
/// slice. On Ctrl-C it stops before the next slice; once the last slice is written it finishes.
fn create_chunks_in_file(
    processor: &mut ChunkProcessor,
    file: &mut GraphFile,
    plan: &Plan,
    interrupt: &Interrupt,
) -> gpu::Result<Outcome> {
    let shape = file.shape();
    let bar = Progress::start(Phase::Writing, shape.total_bytes());
    let mut nodes: Vec<u8> = Vec::new();
    let mut edges: Vec<u8> = Vec::new();
    for (done, chunk) in (0..).zip(plan.chunks(shape)) {
        let bytes = ChunkBytes::new(shape, &chunk);
        nodes.resize(to_usize_range(&bytes.nodes).len(), 0);
        edges.resize(to_usize_range(&bytes.edges).len(), 0);
        if interrupt.is_set() {
            return Ok(Outcome::Interrupted { chunks_done: done });
        }
        processor.create(chunk.start, &mut nodes, &mut edges)?;
        let written = write_chunk(file, &bytes, &nodes, Some(&edges), &bar, interrupt)?;
        if written == Transfer::Stopped {
            return Ok(Outcome::Interrupted { chunks_done: done });
        }
        interrupt.chunk_done();
    }
    bar.finish();
    Ok(Outcome::Finished)
}

/// Runs the ticks over `file`: in every tick each chunk is read, run and its nodes written
/// back, with one bar counting the node bytes written. On Ctrl-C it stops before the next slice;
/// once the last slice of the last tick is written it finishes.
fn tick_in_file(
    run: &mut TickRun,
    file: &mut GraphFile,
    plan: &Plan,
    interrupt: &Interrupt,
) -> gpu::Result<Outcome> {
    let shape = file.shape();
    // A model that learns has its edges written back too.
    let per_tick = if run.processor.learns() {
        shape.total_bytes()
    } else {
        shape.node_section_bytes()
    };
    let bar = Progress::start(Phase::Overwriting, per_tick.saturating_mul(run.ticks));
    let mut nodes: Vec<u8> = Vec::new();
    let mut edges: Vec<u8> = Vec::new();
    let mut outputs: Vec<u8> = Vec::new();
    // The file is whole only between two ticks, so a Ctrl-C doesn't stop a chunk's read or
    // write: the run ends with the tick it came in. The flag stays set, so one more Ctrl-C
    // quits at once and reports the file as it then is.
    let never = Interrupt::without_handler();
    let mut done = 0u64;
    while done < run.ticks {
        for chunk in plan.chunks(shape) {
            let bytes = ChunkBytes::new(shape, &chunk);
            nodes.resize(to_usize_range(&bytes.nodes).len(), 0);
            edges.resize(to_usize_range(&bytes.edges).len(), 0);
            read_chunk(file, &bytes, &mut nodes, &mut edges, None, &never)?;
            run.processor
                .tick_chunk_learning(chunk.start, &mut nodes, &mut edges)?;
            // A part run alone: what it sends to the others has nowhere to go.
            drop(run.processor.take_sent());
            // The edges are written back when the model learns.
            let learned = run.processor.learns().then_some(&edges[..]);
            write_chunk(file, &bytes, &nodes, learned, &bar, &never)?;
            if let Some(recorder) = &mut run.feeds.recorder {
                recorder.records(shape.first_node + chunk.start, &nodes)?;
            }
            if let Some(recorder) = &mut run.feeds.outputs {
                outputs.resize(to_usize((chunk.end - chunk.start) * OUTPUT_BYTES), 0);
                run.processor.read_outputs(&mut outputs)?;
                recorder.records(shape.first_node + chunk.start, &outputs)?;
            }
            interrupt.chunk_done();
        }
        if let Some(recorder) = &mut run.feeds.recorder {
            recorder.end_tick()?;
        }
        if let Some(recorder) = &mut run.feeds.outputs {
            recorder.end_tick()?;
        }
        done += 1;
        let stop = interrupt.is_set();
        if !stop && done < run.ticks {
            run.feeds.deliver_next(run.processor, shape)?;
        }
        run.processor.end_tick()?;
        if let Some(watch) = run.watch {
            watch.at(run.processor.tick(), RunPhase::Computing);
        }
        if stop {
            announce_stop(run.processor.tick());
            break;
        }
    }
    run.ticks = done;
    bar.finish();
    Ok(Outcome::Finished)
}

/// Whether a sliced read or write went through or stopped on Ctrl-C.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transfer {
    Complete,
    Stopped,
}

/// Reads chunk `bytes` of both sections of `file` into `nodes` and `edges`, which hold exactly
/// the chunk's records, in slices of [`IO_SLICE_BYTES`].
fn read_chunk(
    file: &GraphFile,
    bytes: &ChunkBytes,
    nodes: &mut [u8],
    edges: &mut [u8],
    bar: Option<&Progress>,
    interrupt: &Interrupt,
) -> gpu::Result<Transfer> {
    let pieces = [
        (Section::Nodes, bytes.nodes.start, nodes),
        (Section::Edges, bytes.edges.start, edges),
    ];
    for (section, offset, buf) in pieces {
        let transfer = read_slices(file, section, offset, buf, IO_SLICE_BYTES, bar, interrupt)?;
        if transfer == Transfer::Stopped {
            return Ok(Transfer::Stopped);
        }
    }
    Ok(Transfer::Complete)
}

/// Writes `nodes`, and `edges` when given, exactly the records of chunk `bytes`, to their
/// sections of `file` in slices of [`IO_SLICE_BYTES`]. The one place every tier writes chunk data.
fn write_chunk(
    file: &mut GraphFile,
    bytes: &ChunkBytes,
    nodes: &[u8],
    edges: Option<&[u8]>,
    bar: &Progress,
    interrupt: &Interrupt,
) -> gpu::Result<Transfer> {
    let pieces = [
        Some((Section::Nodes, bytes.nodes.start, nodes)),
        edges.map(|edges| (Section::Edges, bytes.edges.start, edges)),
    ];
    for (section, offset, buf) in pieces.into_iter().flatten() {
        let transfer = write_slices(file, section, offset, buf, IO_SLICE_BYTES, bar, interrupt)?;
        if transfer == Transfer::Stopped {
            return Ok(Transfer::Stopped);
        }
    }
    Ok(Transfer::Complete)
}

/// Fills `buf` from `offset` bytes into `section`, `slice_bytes` at a time, advancing `bar` per
/// slice and stopping before a slice if Ctrl-C was pressed.
pub fn read_slices(
    file: &GraphFile,
    section: Section,
    offset: u64,
    buf: &mut [u8],
    slice_bytes: usize,
    bar: Option<&Progress>,
    interrupt: &Interrupt,
) -> gpu::Result<Transfer> {
    let mut at = offset;
    for slice in buf.chunks_mut(slice_bytes) {
        if interrupt.is_set() {
            return Ok(Transfer::Stopped);
        }
        file.read_at(section, at, slice)?;
        at += slice.len() as u64;
        if let Some(bar) = bar {
            bar.advance(slice.len() as u64);
        }
    }
    Ok(Transfer::Complete)
}

/// Writes `buf` at `offset` bytes into `section`, `slice_bytes` at a time, advancing `bar` per
/// slice and stopping before a slice if Ctrl-C was pressed.
fn write_slices(
    file: &mut GraphFile,
    section: Section,
    offset: u64,
    buf: &[u8],
    slice_bytes: usize,
    bar: &Progress,
    interrupt: &Interrupt,
) -> gpu::Result<Transfer> {
    let mut at = offset;
    for slice in buf.chunks(slice_bytes) {
        if interrupt.is_set() {
            return Ok(Transfer::Stopped);
        }
        file.write_at(section, at, slice)?;
        at += slice.len() as u64;
        bar.advance(slice.len() as u64);
    }
    Ok(Transfer::Complete)
}

#[cfg(test)]
mod tests {
    /// Where the node section starts.
    const HEADER: usize = crate::format::HEADER_BYTES as usize;
    use super::*;
    use crate::format::Dimensions;

    /// 7 × 11 × 13 = 1001 nodes, 3 edges per node.
    fn shape() -> Shape {
        Shape::try_new(Dimensions::try_new(&[7, 11, 13]).unwrap(), 3).expect("shape")
    }

    /// Non-zero bytes that differ from one position to the next.
    fn pattern(len: u64, seed: u64) -> Vec<u8> {
        (0..len)
            .map(|k| ((k * 31 + seed) % 251 + 1) as u8)
            .collect()
    }

    #[test]
    fn write_sections_writes_both_sections_of_every_chunk() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let shape = shape();
        let mut file = GraphFile::create_new(&path, shape).expect("create");
        let plan = Plan {
            tier: Tier::Ram,
            chunk_nodes: 60,
            chunk_count: 17,
        };
        let nodes = pattern(shape.node_section_bytes(), 7);
        let edges = pattern(shape.edge_section_bytes(), 11);

        let outcome = write_sections(
            &mut file,
            &plan,
            Phase::Writing,
            &nodes,
            Some(&edges),
            &Interrupt::without_handler(),
        )
        .expect("write");

        assert_eq!(outcome, Outcome::Finished);
        let bytes = fs::read(&path).expect("read");
        let edge_offset = to_usize(shape.edge_section_offset());
        let inbox_offset = to_usize(shape.inbox_section_offset());
        assert!(
            bytes[HEADER..edge_offset] == nodes[..],
            "node section differs"
        );
        assert!(
            bytes[edge_offset..inbox_offset] == edges[..],
            "edge section differs"
        );
    }

    #[test]
    fn signals_between_parts_are_summed_and_ordered_per_receiving_part() {
        use crate::format::Shard;
        // 1001 nodes in 3 parts: 0..333, 333..667, 667..1001.
        let dimensions = Dimensions::try_new(&[7, 11, 13]).unwrap();
        let shapes: Vec<Shape> = (0..3)
            .map(|k| Shape::try_new_shard(dimensions, 3, Shard::try_new(k, 3).unwrap(), 9).unwrap())
            .collect();
        let signal = |to: u64, channel: u32, amount: i32| Sent {
            to,
            channel,
            amount,
        };
        let sent = [
            signal(1000, 0, 5),
            signal(333, 1, -2),
            signal(0, 0, 7),
            signal(333, 1, 9),
            signal(666, 0, 1),
            signal(332, 0, i32::MAX),
            signal(332, 0, 1),
            signal(333, 0, 4),
        ];
        let incoming = |node: u32, channel: u32, amount: i32| Incoming {
            node,
            channel,
            amount,
        };
        let routed = route(&sent, &shapes).expect("route");
        assert_eq!(routed[0], [incoming(0, 0, 7), incoming(332, 0, i32::MIN)]);
        assert_eq!(
            routed[1],
            [incoming(0, 0, 4), incoming(0, 1, 7), incoming(333, 0, 1)]
        );
        assert_eq!(routed[2], [incoming(333, 0, 5)]);
        // The same signals in another order give the same records.
        let mut reversed = sent;
        reversed.reverse();
        assert_eq!(route(&reversed, &shapes).expect("route"), routed);
    }

    #[test]
    fn sliced_reads_and_writes_cover_every_byte() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let shape = shape();
        let mut file = GraphFile::create_new(&path, shape).expect("create");
        let interrupt = Interrupt::without_handler();
        let bar = Progress::start(Phase::Writing, 23);
        let data = pattern(23, 3);

        // 23 bytes in slices of 5: four whole slices and a 3-byte tail.
        let written = write_slices(&mut file, Section::Edges, 12, &data, 5, &bar, &interrupt);
        assert_eq!(written.expect("write"), Transfer::Complete);
        let mut back = vec![0u8; 23];
        let read = read_slices(&file, Section::Edges, 12, &mut back, 7, None, &interrupt);
        assert_eq!(read.expect("read"), Transfer::Complete);

        assert_eq!(back, data);
        let bytes = fs::read(&path).expect("read file");
        let at = to_usize(shape.edge_section_offset()) + 12;
        assert!(bytes[at..at + 23] == data[..], "slices landed elsewhere");
        assert!(
            bytes[at - 1] == 0 && bytes[at + 23] == 0,
            "wrote past the range"
        );
    }

    #[test]
    fn sliced_transfer_stops_before_a_slice_on_ctrl_c() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let shape = shape();
        let mut file = GraphFile::create_new(&path, shape).expect("create");
        let interrupt = Interrupt::without_handler();
        interrupt.set_for_test();
        let bar = Progress::start(Phase::Writing, 23);

        let written = write_slices(&mut file, Section::Nodes, 0, &[1; 23], 5, &bar, &interrupt);
        assert_eq!(written.expect("write"), Transfer::Stopped);
        let mut back = vec![0u8; 23];
        let read = read_slices(&file, Section::Nodes, 0, &mut back, 5, None, &interrupt);
        assert_eq!(read.expect("read"), Transfer::Stopped);
        let bytes = fs::read(&path).expect("read file");
        assert!(
            bytes[HEADER..HEADER + 23].iter().all(|&b| b == 0),
            "a slice was written"
        );
    }
}
