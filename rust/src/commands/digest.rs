//! `spikke digest PATH…`: the tick and a SHA-256 of a network's state, the same for a whole
//! file and for its parts. Only reads.

use std::path::PathBuf;

use aws_lc_rs::digest::{Context, SHA256};

use crate::domain::format::Shape;
use crate::domain::synapse_target::SynapseTargets;
use crate::engine::graph_file::{self, GraphFile, Section};
use crate::engine::sections::{self, IO_SLICE_BYTES, Transfer};
use crate::platform::error;
use crate::platform::interrupt::Interrupt;
use crate::platform::progress::{Phase, Progress};
use crate::platform::size;

/// What goes into the digest before the sections, so that a change to what the digest covers
/// gives other digests.
const DIGEST_LABEL: &[u8] = b"spikke network state 2";

/// Prints the tick and the SHA-256 of the state of the network in `paths`, one file or all its
/// parts: the space, the edges per node, the network id, the model, the tick, and then the node
/// records, the edge records and the inboxes of the whole network in node order, and then the
/// lists of the `synapseTarget` sections in node order: for each node the length of its list as
/// a `u32`, then each entry's source, its index in the space as a `u64`, and its synapse index
/// as a `u32`. Not the bytes of the section: where a file keeps an entry depends on its shard.
/// Parts give what the whole network in one file gives. The files are only read.
pub fn digest(paths: &[PathBuf]) -> error::Result<()> {
    let mut files: Vec<(PathBuf, GraphFile)> = Vec::new();
    for path in paths {
        files.push((path.clone(), GraphFile::open_read_only(path)?));
    }
    let files = graph_file::check_parts(files)?;
    let (shape, tick) = (files[0].1.shape(), files[0].1.tick());
    let mut context = Context::new(&SHA256);
    add_network(&mut context, shape, tick);
    let interrupt = Interrupt::install()?;
    let bar = Progress::start(Phase::Loading, bytes_to_read(&files));
    add_records(&mut context, &files, &bar, &interrupt)?;
    for (_, file) in &files {
        add_lists(&mut context, file, &bar, &interrupt)?;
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

/// Adds what the network is to the digest: the label, the space, the edges per node, the network
/// id, the model, the tick and the channels.
fn add_network(context: &mut Context, shape: Shape, tick: u64) {
    context.update(DIGEST_LABEL);
    context.update(bytemuck::cast_slice(&shape.dimensions.sizes()));
    for field in [shape.edges_per_node, shape.network, shape.model, tick] {
        context.update(&field.to_le_bytes());
    }
    context.update(&shape.channels.to_le_bytes());
}

/// The bytes a digest of `files` reads: every section of every file.
fn bytes_to_read(files: &[(PathBuf, GraphFile)]) -> u64 {
    files
        .iter()
        .map(|(_, file)| {
            file.shape().total_bytes() + file.shape().inbox_section_bytes() + file.targets_len()
        })
        .sum()
}

/// Adds the node records, the edge records and the inboxes of the whole network to the digest,
/// each in node order: a section of every file of `files`, which are in shard order, before the
/// next section.
fn add_records(
    context: &mut Context,
    files: &[(PathBuf, GraphFile)],
    bar: &Progress,
    interrupt: &Interrupt,
) -> error::Result<()> {
    let mut slice = vec![0u8; IO_SLICE_BYTES];
    for section in [Section::Nodes, Section::Edges, Section::Inboxes] {
        for (_, file) in files {
            let shape = file.shape();
            let bytes = match section {
                Section::Nodes => shape.node_section_bytes(),
                Section::Edges => shape.edge_section_bytes(),
                Section::Inboxes => shape.inbox_section_bytes(),
                Section::Targets => unreachable!("the lists are covered below, not as bytes"),
            };
            let mut at = 0u64;
            while at < bytes {
                if interrupt.is_set() {
                    return Err("interrupted: nothing was written".into());
                }
                let len = size::to_usize((bytes - at).min(IO_SLICE_BYTES as u64));
                file.read_at(section, at, &mut slice[..len])?;
                context.update(&slice[..len]);
                bar.advance(len as u64);
                at += len as u64;
            }
        }
    }
    Ok(())
}

/// Adds the lists of `file` to the digest, in node order: for each node the length of its list,
/// then the source and the synapse index of each entry. Not the bytes of the section.
fn add_lists(
    context: &mut Context,
    file: &GraphFile,
    bar: &Progress,
    interrupt: &Interrupt,
) -> error::Result<()> {
    let shape = file.shape();
    let mut bytes = vec![0u8; size::to_usize(file.targets_len())];
    let read = sections::read_slices(
        file,
        Section::Targets,
        0,
        &mut bytes,
        IO_SLICE_BYTES,
        Some(bar),
        interrupt,
    )?;
    if read == Transfer::Stopped {
        return Err("interrupted: nothing was written".into());
    }
    let targets = SynapseTargets::from_bytes(shape, bytes)
        .map_err(|err| format!("{}: {err}", file.path().display()))?;
    for record in 0..shape.nodes {
        let entries = targets.entries(record);
        let length = u32::try_from(entries.len()).map_err(|_| {
            format!(
                "{}: node {record} has a list past u32",
                file.path().display()
            )
        })?;
        context.update(&length.to_le_bytes());
        for entry in entries {
            let source = shape.dimensions.index_of(&entry.source).ok_or_else(|| {
                format!(
                    "{}: a synapse of the list of node {record} comes from outside the space",
                    file.path().display()
                )
            })?;
            context.update(&source.to_le_bytes());
            context.update(&entry.index.to_le_bytes());
        }
    }
    Ok(())
}
