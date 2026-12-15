//! Free disk space, checked before a file is created or overwritten.

use std::path::Path;

use crate::domain::plan::{self, KeptLists};
use crate::engine::options::Options;
use crate::platform::error;
use crate::platform::progress;
use crate::platform::system;

/// Refuses to overwrite the file at `path`, `file_len` bytes long, whose lists are `kept`, when its
/// disk has less free than the file and what its `synapseTarget` section may grow by in the run
/// (`plan::section_growth`: its room, and the appends of the barriers past it), unless
/// `--allow-low-disk`. Returns whether the disk is that low.
pub fn check_disk_to_overwrite(
    path: &Path,
    file_len: u64,
    kept: &KeptLists,
    options: &Options,
) -> error::Result<bool> {
    let needed = file_len.saturating_add(plan::section_growth(
        kept.section,
        kept.shape,
        &kept.barrier,
    ));
    let free = system::free_disk_bytes(path)?;
    let low_disk = free < needed;
    if low_disk && !options.allow_low_disk {
        return Err(format!(
            "{} needs up to {} free to be overwritten safely, its incoming lists (synapseTarget) \
             grown (macOS snapshots can keep the old blocks); {} free. Free up space, or pass \
             --allow-low-disk to overwrite anyway.",
            path.display(),
            progress::human_bytes(needed),
            progress::human_bytes(free)
        )
        .into());
    }
    Ok(low_disk)
}

/// Refuses to create `out` when its disk has less than `file_len` bytes free.
pub fn check_free_disk(out: &Path, file_len: u64) -> error::Result<()> {
    let free = system::free_disk_bytes(out)?;
    if free < file_len {
        return Err(format!(
            "{} needs {} free; {} free on its disk",
            out.display(),
            progress::human_bytes(file_len),
            progress::human_bytes(free)
        )
        .into());
    }
    Ok(())
}
