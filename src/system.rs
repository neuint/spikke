//! Host facts the planner and the safety checks need: total RAM and free disk space.

use std::env;
use std::fs;
use std::path::Path;

use sysinfo::{Disks, MemoryRefreshKind, System};

use crate::gpu;

/// Test-only override of [`free_disk_bytes`], so tests can simulate a full disk.
const FREE_DISK_OVERRIDE: &str = "SPIKKE_TEST_FREE_DISK_BYTES";

/// Installed RAM in bytes, or 0 if the system won't say (the default RAM budget is then 0, and
/// planning asks for `--ram-budget`).
#[must_use]
pub fn total_ram_bytes() -> u64 {
    let Ok(mut system) = System::new() else {
        return 0;
    };
    system.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
    system.total_memory()
}

/// Bytes available to this user on the disk holding `path`, which is a file or the folder a new
/// file goes into (an empty path means the current folder).
///
/// The disk is the one whose mount point is the longest prefix of the canonical path.
/// `SPIKKE_TEST_FREE_DISK_BYTES` replaces the measured value.
pub fn free_disk_bytes(path: &Path) -> gpu::Result<u64> {
    if let Ok(text) = env::var(FREE_DISK_OVERRIDE) {
        return text
            .parse()
            .map_err(|e| format!("{FREE_DISK_OVERRIDE}={text}: {e}").into());
    }
    let path = if path.as_os_str().is_empty() {
        Path::new(".")
    } else {
        path
    };
    let canonical = fs::canonicalize(path)
        .map_err(|e| format!("resolving {} to find its disk: {e}", path.display()))?;
    let disks = Disks::new_with_refreshed_list()
        .map_err(|e| format!("listing disks to find free space: {e}"))?;
    let disk = disks
        .iter()
        .filter(|disk| canonical.starts_with(disk.mount_point()))
        .max_by_key(|disk| disk.mount_point().as_os_str().len())
        .ok_or_else(|| format!("{}: no mounted disk holds it", canonical.display()))?;
    Ok(disk.available_space())
}

#[cfg(test)]
mod tests {
    use super::*;

    // These assume `SPIKKE_TEST_FREE_DISK_BYTES` is unset; only the integration tests set it,
    // and only for the child process.

    #[test]
    fn reports_ram_and_free_space_of_current_folder() {
        assert!(total_ram_bytes() > 0, "every test machine has RAM");
        assert!(free_disk_bytes(Path::new("")).expect("free space") > 0);
    }

    #[test]
    fn missing_path_names_it() {
        let err =
            free_disk_bytes(Path::new("/no/such/folder/anywhere")).expect_err("path doesn't exist");
        assert!(err.to_string().contains("/no/such/folder"), "{err}");
    }
}
