//! `spikke run NETWORK` of a network file that lists no replicas: every shard file of the
//! network, run together in this process, with the socket of the file's `inputs` and
//! `outputs`.

use std::fs;
use std::path::{Path, PathBuf};

use crate::commands::ticks::shards;
use crate::domain::manifest::Manifest;
use crate::engine::graph_file::GraphFile;
use crate::engine::network_file;
use crate::engine::options::Options;
use crate::platform::error;

/// Runs `ticks` ticks of the network the network file at `network` describes, every shard in
/// this process, from the shard files beside it; `flags` are what the command line gives the
/// run.
pub fn run_network(network: &Path, ticks: u64, flags: &Options) -> error::Result<()> {
    let on_disk = network_file::read(network)?;
    let manifest = on_disk.manifest();
    let paths: Vec<PathBuf> = (0..manifest.shards())
        .map(|shard| on_disk.default_file(shard))
        .collect();
    for (shard, path) in paths.iter().enumerate() {
        check_shard_file(path, shard, manifest, network)?;
    }
    let options = on_disk.options(None, flags);
    shards::run_parts(&paths, ticks, &options, on_disk.file().live.as_ref())
}

/// Checks that `path` is there and holds shard `shard` of the network of `manifest`.
fn check_shard_file(
    path: &Path,
    shard: usize,
    manifest: &Manifest,
    network: &Path,
) -> error::Result<()> {
    let (shown, network_shown) = (path.display(), network.display());
    if fs::symlink_metadata(path).is_err() {
        return Err(format!(
            "{shown} is not there: it is the file of shard {shard} of {network_shown}. Create \
             the shard files with: spikke create {network_shown}"
        )
        .into());
    }
    let shape = GraphFile::check_readable(path)?;
    let nodes = &manifest.ranges()[shard];
    let held = shape.first_node..shape.first_node + shape.nodes;
    if shape.network != manifest.network || held != *nodes {
        return Err(format!(
            "{shown} is not shard {shard} of {network_shown}: it holds nodes {}..{} of network \
             {:016x}, and the shard is nodes {}..{} of network {:016x}",
            held.start, held.end, shape.network, nodes.start, nodes.end, manifest.network
        )
        .into());
    }
    Ok(())
}
