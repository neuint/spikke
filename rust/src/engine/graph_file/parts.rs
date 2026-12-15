//! The files of one network: all its parts, at the same tick.

use std::ops::Range;
use std::path::PathBuf;

use crate::domain::format;
use crate::engine::graph_file::file::GraphFile;
use crate::platform::error;

/// Checks that `files` are all the parts of one network, at the same tick and following each
/// other through the space, and returns them in shard order.
pub fn check_parts(
    mut files: Vec<(PathBuf, GraphFile)>,
) -> error::Result<Vec<(PathBuf, GraphFile)>> {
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
    check_tiling(&files)?;
    Ok(files)
}

/// Checks that `files`, every part of one network in shard order, cover its space: each starts
/// at the node the one before it ends at. Parts of two different splits of a network don't.
fn check_tiling(files: &[(PathBuf, GraphFile)]) -> error::Result<()> {
    let total = files[0].1.shape().dimensions.node_count();
    let ranges: Vec<Range<u64>> = files
        .iter()
        .map(|(_, file)| file.shape().first_node..file.shape().first_node + file.shape().nodes)
        .collect();
    let Some(at) = format::tiling_break(&ranges, total) else {
        return Ok(());
    };
    let shown = |index: usize| files[index].0.display();
    let what = match at {
        0 => format!("{} starts at node {}, not 0", shown(0), ranges[0].start),
        at if at == files.len() => format!(
            "{} ends at node {} and the space has {total}",
            shown(at - 1),
            ranges[at - 1].end
        ),
        at => format!(
            "{} holds nodes {}..{} and {} starts at node {}",
            shown(at - 1),
            ranges[at - 1].start,
            ranges[at - 1].end,
            shown(at),
            ranges[at].start
        ),
    };
    Err(format!(
        "{what}: the parts of a network follow each other without gaps or overlap, and these \
         are parts of different splits of it"
    )
    .into())
}
