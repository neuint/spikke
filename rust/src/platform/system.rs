//! Host facts the planner and the safety checks need: total RAM and free disk space; and the
//! system's random bytes, for tokens and network ids.

use std::env;
use std::fs::File;
use std::io::Read as _;
use std::path::Path;

use rustix::fs;
use sysinfo::{MemoryRefreshKind, System};

use crate::platform::error;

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

/// Bytes available to this user on the filesystem holding `path`: the file itself if it exists,
/// otherwise the folder a new file of that name goes into (a bare name means the current folder).
///
/// Asks the filesystem directly (`statvfs`), so tmpfs and network mounts report their own space.
/// `SPIKKE_TEST_FREE_DISK_BYTES` replaces the measured value.
pub fn free_disk_bytes(path: &Path) -> error::Result<u64> {
    if let Ok(text) = env::var(FREE_DISK_OVERRIDE) {
        return text
            .parse()
            .map_err(|e| format!("{FREE_DISK_OVERRIDE}={text}: {e}").into());
    }
    let target = if path.exists() {
        path
    } else {
        match path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        }
    };
    let stat = fs::statvfs(target)
        .map_err(|e| format!("checking free space on {}: {e}", target.display()))?;
    Ok(stat.f_bavail.saturating_mul(stat.f_frsize))
}

/// `N` bytes from the system's random source: unpredictable, for secrets.
pub fn random_bytes<const N: usize>() -> error::Result<[u8; N]> {
    let mut bytes = [0u8; N];
    File::open("/dev/urandom")
        .and_then(|mut source| source.read_exact(&mut bytes))
        .map_err(|e| format!("reading random bytes: {e}"))?;
    Ok(bytes)
}

/// A random number, for a new network's id: two networks made apart won't share one.
pub fn random_u64() -> error::Result<u64> {
    Ok(u64::from_le_bytes(random_bytes()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    // These assume `SPIKKE_TEST_FREE_DISK_BYTES` is unset; only the integration tests set it,
    // and only for the child process.

    #[test]
    fn reports_ram() {
        assert!(total_ram_bytes() > 0, "every test machine has RAM");
    }

    #[test]
    fn free_space_of_existing_folder_and_new_file_name() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(free_disk_bytes(dir.path()).expect("folder") > 0);
        let new_file = dir.path().join("not-yet.bin");
        assert!(free_disk_bytes(&new_file).expect("new file in folder") > 0);
        assert!(free_disk_bytes(Path::new("graph.bin")).expect("bare name") > 0);
    }

    #[test]
    fn missing_folder_names_it() {
        let err = free_disk_bytes(Path::new("/no/such/folder/a.bin")).expect_err("no folder");
        let text = err.to_string();
        assert!(
            text.contains("checking free space on /no/such/folder"),
            "{text}"
        );
    }
}
