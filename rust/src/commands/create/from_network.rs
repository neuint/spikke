//! `spikke create NETWORK [OUT]`: the shard files a network file describes, each a new file as
//! `new_file` makes it, with the shape, the model and the set-up files the network file gives.

use std::path::{Path, PathBuf};

use crate::commands::create::new_file;
use crate::engine::network_file::{self, OnDisk, Selection};
use crate::engine::options::Options;
use crate::platform::error;
use crate::platform::interrupt::Interrupt;

/// One shard file to create.
struct Target {
    shard: u32,
    file: PathBuf,
    /// What its machine runs with.
    options: Options,
}

/// Creates the shard files of the network file `network`: the shard of the replica that
/// `selection` names, or the shard it names, or every shard. `out` is the one file to create,
/// in place of where the network file says; `flags` are the budgets and the adapter given.
/// Nothing is created when one of the files exists.
pub fn create_from(
    network: &Path,
    out: Option<&Path>,
    selection: &Selection,
    flags: &Options,
) -> error::Result<()> {
    let on_disk = network_file::read(network)?;
    let targets = targets(&on_disk, out, selection, flags)?;
    for target in &targets {
        new_file::check_new_path(&target.file)?;
    }
    let mut interrupt: Option<Interrupt> = None;
    for (done, target) in targets.iter().enumerate() {
        if interrupt.as_ref().is_some_and(Interrupt::is_set) {
            return Err(format!(
                "interrupted: {done} of the {} shard files were created",
                targets.len()
            )
            .into());
        }
        let shape = on_disk.manifest().shape(target.shard)?;
        new_file::create_next(shape, &target.file, &target.options, &mut interrupt)?;
    }
    Ok(())
}

/// The files to create, in shard order. With no shard and no replica named, every shard gets
/// the file's default name and the options of no replica: the files of a network made on one
/// machine.
fn targets(
    on_disk: &OnDisk,
    out: Option<&Path>,
    selection: &Selection,
    flags: &Options,
) -> error::Result<Vec<Target>> {
    let manifest = on_disk.manifest();
    let shown = on_disk.path().display();
    let replica = manifest
        .find_replica(None, selection.replica.as_deref(), selection.shard)
        .map_err(|e| format!("{shown}: {e}"))?;
    let shards: Vec<u32> = match (replica, selection.shard) {
        (Some(replica), _) => vec![replica.shard],
        (None, Some(shard)) => vec![shard],
        (None, None) => (0..manifest.shards()).collect(),
    };
    if out.is_some() && shards.len() > 1 {
        return Err(format!(
            "{shown} describes {} shards, and OUT names one file: say which shard to create \
             there with --shard K, or leave OUT out to create them all beside {shown}",
            shards.len()
        )
        .into());
    }
    Ok(shards
        .into_iter()
        .map(|shard| Target {
            shard,
            file: on_disk.shard_file(shard, replica, out),
            options: on_disk.options(replica, flags),
        })
        .collect())
}
