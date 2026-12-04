//! Runs a parsed [`Command`]: checks, planning, the chunk loops of each tier, and the messages
//! on stdout.

use std::fs;
use std::ops::Range;
use std::path::Path;
use std::time::Instant;

use crate::chunk_processor::ChunkProcessor;
use crate::cli::{Command, Options};
use crate::format::{EDGE_BYTES, NODE_BYTES, Shape, Status};
use crate::gpu::{self, Gpu};
use crate::graph_file::{GraphFile, Section};
use crate::interrupt::Interrupt;
use crate::plan::{self, Budgets, Plan, Tier};
use crate::progress::{self, Phase, Progress};
use crate::system;

/// Executes `command`.
pub fn run(command: Command) -> gpu::Result<()> {
    match command {
        Command::Help => {
            print_usage();
            Ok(())
        }
        Command::Info => gpu::print_adapters(),
        Command::New {
            shape,
            out,
            options,
        } => create(shape, &out, &options),
        Command::Process { .. } => Err("not implemented yet".into()),
    }
}

fn print_usage() {
    println!(
        "\
usage: spikke NODES EDGES [OUT] [--ram-budget SIZE] [--gpu-budget SIZE]
       spikke PATH [--ram-budget SIZE] [--gpu-budget SIZE] [--allow-low-disk]
       spikke info

  NODES EDGES [OUT]  create the graph file OUT (default graph.bin) with NODES nodes
                     and EDGES edges per node, and process every node; refuses an
                     OUT that already exists
  PATH               process an existing graph file in place
  info               list the WebGPU adapters

  --ram-budget SIZE  host memory to use (default: half of the RAM)
  --gpu-budget SIZE  GPU memory per chunk (default: the GPU's largest buffer; on
                     shared memory at most a quarter of the RAM budget)
  --allow-low-disk   overwrite PATH even when the free disk space is less than its
                     size (macOS snapshots can keep the old blocks)

SIZE is bytes or a number with a K, M or G suffix (powers of 1024). A node takes
12 bytes and an edge 14 bytes, after a 64-byte header. Graphs that don't fit the
budgets are streamed through the GPU in chunks, from RAM or from the file."
    );
}

/// Node and edge byte offsets of one chunk within their sections.
struct ChunkBytes {
    nodes: Range<u64>,
    edges: Range<u64>,
}

impl ChunkBytes {
    fn new(shape: Shape, chunk: &Range<u64>) -> ChunkBytes {
        let edge_bytes_per_node = shape.edges_per_node * EDGE_BYTES;
        ChunkBytes {
            nodes: chunk.start * NODE_BYTES..chunk.end * NODE_BYTES,
            edges: chunk.start * edge_bytes_per_node..chunk.end * edge_bytes_per_node,
        }
    }

    fn len(&self) -> u64 {
        (self.nodes.end - self.nodes.start) + (self.edges.end - self.edges.start)
    }
}

/// How a chunk loop ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Finished,
    Interrupted,
}

/// Converts an in-memory size; `usize` is 64 bits on every supported target.
fn to_usize(bytes: u64) -> usize {
    usize::try_from(bytes).expect("usize is 64 bits on supported targets")
}

fn to_usize_range(range: &Range<u64>) -> Range<usize> {
    to_usize(range.start)..to_usize(range.end)
}

/// Creates `out` with the given shape and processes every node (spec "Run flow" 1 and 2).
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
    if !folder.exists() {
        return Err(format!("{shown}: folder {} doesn't exist", folder.display()).into());
    }

    let gpu = Gpu::try_new()?;
    let limits = gpu.plan_limits();
    let budgets = Budgets::resolve(
        &limits,
        system::total_ram_bytes(),
        options.ram_budget,
        options.gpu_budget,
    );
    let plan = plan::plan(shape, &limits, &budgets)?;

    let free = system::free_disk_bytes(folder)?;
    if free < shape.file_len() {
        return Err(format!(
            "{shown} needs {} free; {} free on its disk",
            progress::human_bytes(shape.file_len()),
            progress::human_bytes(free)
        )
        .into());
    }

    println!("Using {}", gpu.describe());
    print_plan(out, shape, &budgets, &plan);

    let interrupt = Interrupt::install()?;
    let start = Instant::now();
    let mut processor = ChunkProcessor::try_new(&gpu, shape, plan.chunk_nodes)?;
    match plan.tier {
        Tier::Gpu | Tier::Ram => create_from_ram(&mut processor, shape, &plan, out, &interrupt)?,
        Tier::File => create_in_file(&mut processor, shape, &plan, out, &interrupt)?,
    }
    println!(
        "done: {shown} written in {:.1?}, all {} nodes processed",
        start.elapsed(),
        shape.nodes
    );
    Ok(())
}

/// Prints the graph size and the chosen tier and chunking.
fn print_plan(path: &Path, shape: Shape, budgets: &Budgets, plan: &Plan) {
    let bytes_per_node = NODE_BYTES + shape.edges_per_node * EDGE_BYTES;
    println!(
        "{}: {} nodes × {} edges per node = {}",
        path.display(),
        shape.nodes,
        shape.edges_per_node,
        progress::human_bytes(shape.total_bytes())
    );
    println!(
        "tier: {} (RAM budget {}, GPU budget {}), {} per chunk, {} chunks",
        plan.tier,
        progress::human_bytes(budgets.ram_bytes),
        progress::human_bytes(budgets.gpu_bytes),
        progress::human_bytes(plan.chunk_nodes * bytes_per_node),
        plan.chunk_count
    );
}

/// GPU and RAM tiers: processes zeroed sections in RAM, then writes them to a new `out`.
fn create_from_ram(
    processor: &mut ChunkProcessor,
    shape: Shape,
    plan: &Plan,
    out: &Path,
    interrupt: &Interrupt,
) -> gpu::Result<()> {
    let mut nodes = vec![0u8; to_usize(shape.node_section_bytes())];
    let mut edges = vec![0u8; to_usize(shape.edge_section_bytes())];
    if process_in_ram(processor, shape, plan, &mut nodes, &mut edges, interrupt)?
        == Outcome::Interrupted
    {
        return Err("interrupted: nothing was written".into());
    }
    let mut file = GraphFile::create_new(out, shape)?;
    remove_on_error(out, || {
        let outcome = write_sections(&mut file, plan, &nodes, &edges, interrupt)?;
        if outcome == Outcome::Interrupted {
            return Err(format!("interrupted: {} was not created", out.display()).into());
        }
        file.sync()?;
        file.set_status(Status::Complete)
    })
}

/// File tier: creates `out` at full size and streams each chunk through RAM and the GPU.
fn create_in_file(
    processor: &mut ChunkProcessor,
    shape: Shape,
    plan: &Plan,
    out: &Path,
    interrupt: &Interrupt,
) -> gpu::Result<()> {
    let mut file = GraphFile::create_new(out, shape)?;
    remove_on_error(out, || {
        let outcome = process_in_file(processor, &mut file, plan, Phase::Writing, interrupt)?;
        if outcome == Outcome::Interrupted {
            return Err(format!("interrupted: {} was not created", out.display()).into());
        }
        file.sync()?;
        file.set_status(Status::Complete)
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

/// Processes every chunk of sections held in RAM, with a `processing` bar.
fn process_in_ram(
    processor: &mut ChunkProcessor,
    shape: Shape,
    plan: &Plan,
    nodes: &mut [u8],
    edges: &mut [u8],
    interrupt: &Interrupt,
) -> gpu::Result<Outcome> {
    let bar = Progress::start(Phase::Processing, shape.total_bytes());
    for chunk in plan.chunks(shape) {
        let bytes = ChunkBytes::new(shape, &chunk);
        processor.process(
            chunk.start,
            &mut nodes[to_usize_range(&bytes.nodes)],
            &mut edges[to_usize_range(&bytes.edges)],
        )?;
        bar.advance(bytes.len());
        interrupt.chunk_done();
        if interrupt.is_set() {
            return Ok(Outcome::Interrupted);
        }
    }
    bar.finish();
    Ok(Outcome::Finished)
}

/// Writes both sections to `file` chunk by chunk, with a `writing` bar, stopping between chunks
/// on Ctrl-C.
fn write_sections(
    file: &mut GraphFile,
    plan: &Plan,
    nodes: &[u8],
    edges: &[u8],
    interrupt: &Interrupt,
) -> gpu::Result<Outcome> {
    let shape = file.shape();
    let bar = Progress::start(Phase::Writing, shape.total_bytes());
    for chunk in plan.chunks(shape) {
        if interrupt.is_set() {
            return Ok(Outcome::Interrupted);
        }
        let bytes = ChunkBytes::new(shape, &chunk);
        file.write_at(
            Section::Nodes,
            bytes.nodes.start,
            &nodes[to_usize_range(&bytes.nodes)],
        )?;
        file.write_at(
            Section::Edges,
            bytes.edges.start,
            &edges[to_usize_range(&bytes.edges)],
        )?;
        bar.advance(bytes.len());
    }
    bar.finish();
    Ok(Outcome::Finished)
}

/// Reads, processes and writes back every chunk of `file`, with one bar for `phase` counting
/// bytes written.
fn process_in_file(
    processor: &mut ChunkProcessor,
    file: &mut GraphFile,
    plan: &Plan,
    phase: Phase,
    interrupt: &Interrupt,
) -> gpu::Result<Outcome> {
    let shape = file.shape();
    let bar = Progress::start(phase, shape.total_bytes());
    let mut nodes: Vec<u8> = Vec::new();
    let mut edges: Vec<u8> = Vec::new();
    for chunk in plan.chunks(shape) {
        let bytes = ChunkBytes::new(shape, &chunk);
        nodes.resize(to_usize_range(&bytes.nodes).len(), 0);
        edges.resize(to_usize_range(&bytes.edges).len(), 0);
        file.read_at(Section::Nodes, bytes.nodes.start, &mut nodes)?;
        file.read_at(Section::Edges, bytes.edges.start, &mut edges)?;
        processor.process(chunk.start, &mut nodes, &mut edges)?;
        file.write_at(Section::Nodes, bytes.nodes.start, &nodes)?;
        file.write_at(Section::Edges, bytes.edges.start, &edges)?;
        bar.advance(bytes.len());
        interrupt.chunk_done();
        if interrupt.is_set() {
            return Ok(Outcome::Interrupted);
        }
    }
    bar.finish();
    Ok(Outcome::Finished)
}
