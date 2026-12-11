//! Runs a parsed [`Command`]: checks, planning, the chunk loops of each tier, and the messages
//! on stdout.

use std::error::Error;
use std::fs;
use std::ops::Range;
use std::path::Path;
use std::time::Instant;

use crate::chunk_processor::ChunkProcessor;
use crate::cli::{Command, KeyAction, Options};
use crate::format::{EDGE_BYTES, NODE_BYTES, Shape, Shard, Status};
use crate::gpu::{self, Gpu};
use crate::graph_file::{GraphFile, Section};
use crate::identity::Identity;
use crate::interrupt::Interrupt;
use crate::monitor_server;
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
        Command::Process { path, options } => process_in_place(&path, &options),
        Command::Monitor {
            paths,
            port,
            dev_origin,
            link,
        } => monitor_server::serve(&paths, port, dev_origin, link.as_ref()),
        Command::Key { action, path } => key(action, &path),
    }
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
usage: spikke SPACE EDGES [OUT] [--shard K/N] [--network ID] [--ram-budget SIZE]
                                [--gpu-budget SIZE] [--adapter NAME]
       spikke PATH [--ram-budget SIZE] [--gpu-budget SIZE] [--adapter NAME]
                   [--allow-low-disk]
       spikke info
       spikke key new FILE | spikke key show FILE
       spikke monitor [PATH…] [--port NUMBER] [--dev-origin URL]
                      [--identity FILE [--listen ADDRESS] [--peers FILE] [--name NAME]]

  SPACE EDGES [OUT]  create the graph file OUT (default graph.bin) with a node at
                     every point of SPACE and EDGES edges per node, and process
                     every node; refuses an OUT that already exists
  PATH               process an existing graph file in place
  info               list the WebGPU adapters
  key new FILE       make this machine's key pair in the new file FILE and print its
                     public key, for the peers files of the other machines
  key show FILE      print the public key of FILE again
  monitor [PATH…]    serve a web page on 127.0.0.1 that shows the graph files PATH…:
                     their space, and any range of nodes and edges as bytes; it
                     only reads, and prints the link to open; with --identity it
                     also shows the files of the monitors in --peers, so the parts
                     of a network on different machines appear as one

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
  --identity FILE    monitor: this machine's key pair (see key new), which it
                     proves to the other machines over TLS
  --listen ADDRESS   monitor: accept the other machines on HOST:PORT, such as
                     0.0.0.0:7701; they must prove a key listed in --peers
  --peers FILE       monitor: the other machines, one per line as NAME ADDRESS KEY
  --name NAME        monitor: what this machine's own files are listed under
                     (default: local)

SPACE is the size of each dimension, 1 to 5 of them joined by 'x', each at most
65536: 1000 is a line of 1000 nodes, 64x64x16 a 64 × 64 × 16 grid.
SIZE is bytes or a number with a K, M or G suffix (powers of 1024). A node takes
{NODE_BYTES} bytes and an edge {EDGE_BYTES} bytes, after an 80-byte header. Graphs that don't fit
the budgets are streamed through the GPU in chunks, from RAM or from the file."
    );
}

/// Host-side reads and writes inside a chunk go in slices of this many bytes (64 MiB), so the
/// progress bars move and Ctrl-C is noticed at least once per slice. Slices are read into and
/// written from the chunk buffers, so they cost no extra memory.
const IO_SLICE_BYTES: usize = 64 << 20;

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

    fn byte_count(&self) -> u64 {
        (self.nodes.end - self.nodes.start) + (self.edges.end - self.edges.start)
    }
}

/// How a chunk loop ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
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
}

impl Setup {
    /// Picks the GPU, resolves the budgets and plans the chunks for `shape`.
    fn try_new(shape: Shape, options: &Options) -> gpu::Result<Setup> {
        let gpu = Gpu::try_new(options.adapter.as_deref())?;
        let limits = gpu.plan_limits();
        let budgets = Budgets::resolve(
            &limits,
            system::total_ram_bytes(),
            options.ram_budget,
            options.gpu_budget,
        );
        let plan = plan::plan(shape, &limits, &budgets)?;
        Ok(Setup { gpu, budgets, plan })
    }

    /// Prints the GPU, the graph size and the chosen tier and chunking.
    fn print(&self, path: &Path, shape: Shape) {
        let bytes_per_node = NODE_BYTES + shape.edges_per_node * EDGE_BYTES;
        println!("Using {}", self.gpu.describe());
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
        println!(
            "tier: {} (RAM budget {}, GPU budget {}), {} per chunk, {} chunks",
            self.plan.tier,
            progress::human_bytes(self.budgets.ram_bytes),
            progress::human_bytes(self.budgets.gpu_bytes),
            progress::human_bytes(self.plan.chunk_nodes * bytes_per_node),
            self.plan.chunk_count
        );
    }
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
    if !folder.is_dir() {
        return Err(format!("{shown}: folder {} doesn't exist", folder.display()).into());
    }

    let setup = Setup::try_new(shape, options)?;

    let free = system::free_disk_bytes(out)?;
    if free < shape.file_len() {
        return Err(format!(
            "{shown} needs {} free; {} free on its disk",
            progress::human_bytes(shape.file_len()),
            progress::human_bytes(free)
        )
        .into());
    }

    setup.print(out, shape);

    let interrupt = Interrupt::install()?;
    let start = Instant::now();
    let plan = &setup.plan;
    let mut processor = ChunkProcessor::try_new(&setup.gpu, shape, plan.chunk_nodes)?;
    match plan.tier {
        Tier::Gpu | Tier::Ram => create_from_ram(&mut processor, shape, plan, out, &interrupt)?,
        Tier::File => create_in_file(&mut processor, shape, plan, out, &interrupt)?,
    }
    println!(
        "done: {shown} written in {}, all {} nodes processed (GPU time {})",
        progress::human_duration(start.elapsed()),
        shape.nodes,
        progress::human_duration(processor.gpu_time())
    );
    Ok(())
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
    let outcome = process_in_ram(processor, shape, plan, &mut nodes, &mut edges, interrupt)?;
    if outcome != Outcome::Finished {
        return Err("interrupted: nothing was written".into());
    }
    let mut file = interrupt.create_file(out, || GraphFile::create_new(out, shape))?;
    remove_on_error(out, || {
        let outcome = write_sections(&mut file, plan, Phase::Writing, &nodes, &edges, interrupt)?;
        if outcome != Outcome::Finished {
            return Err(format!("interrupted: {} was not created", out.display()).into());
        }
        file.sync()?;
        interrupt.complete_file(|| file.set_status(Status::Complete))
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
    let mut file = interrupt.create_file(out, || GraphFile::create_new(out, shape))?;
    remove_on_error(out, || {
        let outcome = process_in_file(processor, &mut file, plan, Phase::Writing, interrupt)?;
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

/// Processes the existing graph file at `path` and overwrites it (spec "Run flow" 3 and 4).
fn process_in_place(path: &Path, options: &Options) -> gpu::Result<()> {
    let shown = path.display();
    // A damaged header is reported before a missing write permission, and both before any GPU
    // work; opening for writing here leaves a read-only file untouched.
    let shape = GraphFile::check_readable(path)?;
    let mut file = GraphFile::open(path)?;
    let setup = Setup::try_new(shape, options)?;
    setup.print(path, shape);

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
    let mut processor = ChunkProcessor::try_new(&setup.gpu, shape, plan.chunk_nodes)?;
    match plan.tier {
        Tier::Gpu | Tier::Ram => {
            overwrite_from_ram(&mut processor, &mut file, plan, low_disk, &interrupt)?;
        }
        Tier::File => overwrite(&mut file, plan, low_disk, &interrupt, |file| {
            process_in_file(&mut processor, file, plan, Phase::Overwriting, &interrupt)
        })?,
    }
    println!(
        "done: {shown} overwritten in {}, all {} nodes processed (GPU time {})",
        progress::human_duration(start.elapsed()),
        shape.nodes,
        progress::human_duration(processor.gpu_time())
    );
    Ok(())
}

/// GPU and RAM tiers: loads both sections and processes them in RAM, then writes them back over
/// `file`. Until every chunk is processed the file is only read.
fn overwrite_from_ram(
    processor: &mut ChunkProcessor,
    file: &mut GraphFile,
    plan: &Plan,
    low_disk: bool,
    interrupt: &Interrupt,
) -> gpu::Result<()> {
    let shape = file.shape();
    let mut nodes = vec![0u8; to_usize(shape.node_section_bytes())];
    let mut edges = vec![0u8; to_usize(shape.edge_section_bytes())];
    let interrupted = load_sections(file, plan, &mut nodes, &mut edges, interrupt)?
        != Outcome::Finished
        || process_in_ram(processor, shape, plan, &mut nodes, &mut edges, interrupt)?
            != Outcome::Finished;
    if interrupted {
        return Err(format!("interrupted: {} unchanged", file.path().display()).into());
    }
    overwrite(file, plan, low_disk, interrupt, |file| {
        write_sections(file, plan, Phase::Overwriting, &nodes, &edges, interrupt)
    })
}

/// Prints the overwrite warning, marks `file` as being written, runs `write` (the chunk loop
/// that writes over it), then syncs and marks it complete.
///
/// A Ctrl-C before the status changes leaves the file unchanged. After that, an interrupt before
/// the last chunk is written, or an error, leaves the status at "being written", so the file is
/// refused from then on, and the error says it is corrupted. Once every chunk is written, a Ctrl-C
/// no longer stops the run: it syncs and marks the file complete.
fn overwrite(
    file: &mut GraphFile,
    plan: &Plan,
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
            "interrupted: {shown} is corrupted ({chunks_done} of {} chunks done)",
            plan.chunk_count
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
fn load_sections(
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
    for (done, chunk) in (1..).zip(plan.chunks(shape)) {
        let bytes = ChunkBytes::new(shape, &chunk);
        processor.process(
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

/// Writes both sections to `file` chunk by chunk, with a bar for `phase` that moves per slice. On
/// Ctrl-C it stops before the next slice; once the last slice is written it finishes, so a
/// Ctrl-C at the very end doesn't discard a complete file.
fn write_sections(
    file: &mut GraphFile,
    plan: &Plan,
    phase: Phase,
    nodes: &[u8],
    edges: &[u8],
    interrupt: &Interrupt,
) -> gpu::Result<Outcome> {
    let shape = file.shape();
    let bar = Progress::start(phase, shape.total_bytes());
    for (done, chunk) in (0..).zip(plan.chunks(shape)) {
        let bytes = ChunkBytes::new(shape, &chunk);
        let transfer = write_chunk(
            file,
            &bytes,
            &nodes[to_usize_range(&bytes.nodes)],
            &edges[to_usize_range(&bytes.edges)],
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

/// Reads, processes and writes back every chunk of `file`, with one bar for `phase` counting
/// bytes written per slice. On Ctrl-C it stops before the next slice; once the last slice is
/// written it finishes.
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
    for (done, chunk) in (0..).zip(plan.chunks(shape)) {
        let bytes = ChunkBytes::new(shape, &chunk);
        nodes.resize(to_usize_range(&bytes.nodes).len(), 0);
        edges.resize(to_usize_range(&bytes.edges).len(), 0);
        let read = read_chunk(file, &bytes, &mut nodes, &mut edges, None, interrupt)?;
        if read == Transfer::Stopped {
            return Ok(Outcome::Interrupted { chunks_done: done });
        }
        processor.process(chunk.start, &mut nodes, &mut edges)?;
        let written = write_chunk(file, &bytes, &nodes, &edges, &bar, interrupt)?;
        if written == Transfer::Stopped {
            return Ok(Outcome::Interrupted { chunks_done: done });
        }
        interrupt.chunk_done();
    }
    bar.finish();
    Ok(Outcome::Finished)
}

/// Whether a sliced read or write went through or stopped on Ctrl-C.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Transfer {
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

/// Writes `nodes` and `edges`, exactly the records of chunk `bytes`, to both sections of `file`
/// in slices of [`IO_SLICE_BYTES`]. The one place every tier writes chunk data.
fn write_chunk(
    file: &mut GraphFile,
    bytes: &ChunkBytes,
    nodes: &[u8],
    edges: &[u8],
    bar: &Progress,
    interrupt: &Interrupt,
) -> gpu::Result<Transfer> {
    let pieces = [
        (Section::Nodes, bytes.nodes.start, nodes),
        (Section::Edges, bytes.edges.start, edges),
    ];
    for (section, offset, buf) in pieces {
        let transfer = write_slices(file, section, offset, buf, IO_SLICE_BYTES, bar, interrupt)?;
        if transfer == Transfer::Stopped {
            return Ok(Transfer::Stopped);
        }
    }
    Ok(Transfer::Complete)
}

/// Fills `buf` from `offset` bytes into `section`, `slice_bytes` at a time, advancing `bar` per
/// slice and stopping before a slice if Ctrl-C was pressed.
fn read_slices(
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
            &edges,
            &Interrupt::without_handler(),
        )
        .expect("write");

        assert_eq!(outcome, Outcome::Finished);
        let bytes = fs::read(&path).expect("read");
        let edge_offset = to_usize(shape.edge_section_offset());
        assert!(bytes[80..edge_offset] == nodes[..], "node section differs");
        assert!(bytes[edge_offset..] == edges[..], "edge section differs");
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
            bytes[80..103].iter().all(|&b| b == 0),
            "a slice was written"
        );
    }
}
