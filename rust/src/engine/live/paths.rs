//! Where a run's socket and its kept history are: directories only this user can read.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::platform::hash;

/// The directory of the sockets, in place of the one in the temporary directory.
const DIRECTORY: &str = "SPIKKE_RUN_DIR";

/// The directory of what runs keep for afterwards, in place of the user's state directory
/// (and of [`DIRECTORY`], which names that one too when this isn't given).
const KEPT_DIRECTORY: &str = "SPIKKE_STATE_DIR";

/// The directory the sockets are in.
pub(super) fn directory() -> PathBuf {
    if let Some(given) = env::var_os(DIRECTORY) {
        return PathBuf::from(given);
    }
    if let Some(runtime) = env::var_os("XDG_RUNTIME_DIR") {
        return PathBuf::from(runtime).join("spikke");
    }
    // The temporary directory is shared on Linux: the user's name keeps two users apart, and
    // `private` below refuses a directory someone else made.
    let user = env::var("USER").unwrap_or_default();
    env::temp_dir().join(format!("spikke-{user}"))
}

/// Whether only its owner can enter `directory`.
pub(super) fn private(directory: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(directory).is_ok_and(|about| about.permissions().mode() & 0o077 == 0)
}

/// Where the replica that holds `file` listens, if the file exists.
pub(super) fn socket_path(file: &Path) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let full = fs::canonicalize(file).ok()?;
    let hash = hash::sha256(&[b"spikke live 1", full.as_os_str().as_bytes()]);
    Some(directory().join(format!("{}.sock", hash::hex(&hash[..8]))))
}

/// The directory of what runs keep for afterwards. It outlives a reboot, unlike the sockets'.
pub(super) fn kept_directory() -> PathBuf {
    if let Some(given) = env::var_os(KEPT_DIRECTORY).or_else(|| env::var_os(DIRECTORY)) {
        return PathBuf::from(given);
    }
    if let Some(state) = env::var_os("XDG_STATE_HOME") {
        return PathBuf::from(state).join("spikke");
    }
    match env::var_os("HOME") {
        Some(home) if cfg!(target_os = "macos") => {
            PathBuf::from(home).join("Library/Application Support/spikke")
        }
        Some(home) => PathBuf::from(home).join(".local/state/spikke"),
        // Nowhere of the user's own: with the sockets, until that directory is cleared.
        None => directory(),
    }
}
