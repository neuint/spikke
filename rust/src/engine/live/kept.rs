//! The `.kept` file: the traffic history and events a run leaves for the monitor and for the
//! next run of the file, found again for a file that was moved.

use std::fs::{self, DirBuilder};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::time::Duration;

use serde_json::Value;

use crate::domain::format::Shape;
use crate::engine::live::paths;
use crate::engine::live::socket::MAX_BODY;
use crate::platform::hash;

/// How long what a run kept for the monitor stays after it was last written.
const KEPT_FOR: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// What tells a graph file from every other, wherever it is: the part of a network it holds,
/// and where and what it is on disk.
struct Identity {
    /// `NETWORK.SHARDofCOUNT.`: what the name of everything kept for this part of this network
    /// starts with.
    part: String,
    path: PathBuf,
    device: u64,
    inode: u64,
}

impl Identity {
    fn of(file: &Path, shape: &Shape) -> Option<Identity> {
        use std::os::unix::fs::MetadataExt;
        let path = fs::canonicalize(file).ok()?;
        let about = fs::metadata(&path).ok()?;
        let (shard, network) = (shape.shard, shape.network);
        Some(Identity {
            part: format!("{network:016x}.{}of{}.", shard.index(), shard.count()),
            path,
            device: about.dev(),
            inode: about.ino(),
        })
    }

    /// The name of what is kept for the file where it is now.
    fn name(&self) -> String {
        use std::os::unix::ffi::OsStrExt;
        let hash = hash::sha256(&[b"spikke kept 1", self.path.as_os_str().as_bytes()]);
        format!("{}{}.kept", self.part, hash::hex(&hash[..8]))
    }

    /// Whether `about`, the file a run kept something for, is this file before it was moved:
    /// the same file on disk under another path, or, when nothing is at its path any more, a
    /// file of the same name (a move to another disk makes a new file of an old one).
    fn moved_from(&self, about: &Value) -> bool {
        let was = Path::new(about["path"].as_str().unwrap_or_default());
        if was == self.path {
            return false;
        }
        if about["device"].as_u64() == Some(self.device)
            && about["inode"].as_u64() == Some(self.inode)
        {
            return true;
        }
        !was.exists() && was.file_name() == self.path.file_name()
    }
}

/// The value in the file `path` of what a run kept, if it can be read.
fn read_kept(path: &Path) -> Option<Value> {
    let mut bytes: Vec<u8> = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_BODY)
        .read_to_end(&mut bytes)
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Where in `directory` what a run kept for the file is: under the file's path, or, for a
/// file that was moved since, under the path it had (the last written, if there are several).
fn find_kept(directory: &Path, identity: &Identity) -> Option<(PathBuf, Value)> {
    if !paths::private(directory) {
        return None;
    }
    let own = directory.join(identity.name());
    if let Some(value) = read_kept(&own) {
        return Some((own, value));
    }
    let mut found: Option<(std::time::SystemTime, PathBuf, Value)> = None;
    for entry in fs::read_dir(directory).ok()?.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with(&identity.part) || !name.ends_with(".kept") {
            continue;
        }
        let Some(value) = read_kept(&entry.path()) else {
            continue;
        };
        if !identity.moved_from(&value["file"]) {
            continue;
        }
        let Ok(written) = entry.metadata().and_then(|about| about.modified()) else {
            continue;
        };
        if found.as_ref().is_none_or(|(latest, ..)| written > *latest) {
            found = Some((written, entry.path(), value));
        }
    }
    found.map(|(_, path, value)| (path, value))
}

fn keep_in(directory: &Path, file: &Path, shape: &Shape, value: &Value) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let identity =
        Identity::of(file, shape).ok_or_else(|| io::Error::other("the file has no path"))?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)?;
    if !paths::private(directory) {
        return Err(io::Error::other(
            "the directory can be entered by other users",
        ));
    }
    let path = directory.join(identity.name());
    let whole = serde_json::json!({
        "file": {
            "path": identity.path.to_string_lossy(),
            "device": identity.device,
            "inode": identity.inode,
        },
        "kept": value,
    });
    let partial = path.with_extension(format!("kept.{}", std::process::id()));
    let written = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&partial)
        .and_then(|mut out| out.write_all(whole.to_string().as_bytes()))
        .and_then(|()| fs::rename(&partial, &path));
    if written.is_err() {
        let _ = fs::remove_file(&partial);
    }
    written
}

/// Writes `value` as what the run of `file`, which holds `shape`, leaves for the monitor and
/// for the next run: to a file of its own first, then renamed, so a reader never sees half of
/// it.
pub fn keep(file: &Path, shape: &Shape, value: &Value) -> io::Result<()> {
    let directory = paths::kept_directory();
    let kept = keep_in(&directory, file, shape, value);
    // What runs kept long ago shows nothing any more: a history is a day long.
    static SWEPT: Once = Once::new();
    SWEPT.call_once(|| sweep(&directory));
    kept
}

/// Removes what runs kept in `directory` more than `KEPT_FOR` ago. Best effort.
fn sweep(directory: &Path) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let old = entry
            .metadata()
            .and_then(|about| about.modified())
            .is_ok_and(|at| at.elapsed().is_ok_and(|age| age > KEPT_FOR));
        if old
            && path
                .extension()
                .is_some_and(|extension| extension == "kept")
        {
            let _ = fs::remove_file(path);
        }
    }
}

/// What the last run of `file`, which holds `shape`, kept, if it is there and can be read:
/// also when the file was moved since. Only reads: this is the monitor's side.
#[must_use]
pub fn kept(file: &Path, shape: &Shape) -> Option<Value> {
    let identity = Identity::of(file, shape)?;
    let (_, mut whole) = find_kept(&paths::kept_directory(), &identity)?;
    Some(whole["kept"].take())
}

/// What the last run of `file` kept, for the run that holds the file now to go on from. What
/// was kept for a file that was moved since becomes what is kept for it where it is now.
#[must_use]
pub fn take_up(file: &Path, shape: &Shape) -> Option<Value> {
    take_up_in(&paths::kept_directory(), file, shape)
}

fn take_up_in(directory: &Path, file: &Path, shape: &Shape) -> Option<Value> {
    let identity = Identity::of(file, shape)?;
    let (path, mut whole) = find_kept(directory, &identity)?;
    let own = directory.join(identity.name());
    if path != own {
        // Best effort: if it stays, the file's next run finds it the same way.
        let _ = fs::rename(&path, &own);
    }
    Some(whole["kept"].take())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(network: u64, shard: u32) -> Shape {
        use crate::domain::format::{Dimensions, Shard};
        let dimensions = Dimensions::try_new(&[8]).expect("a space");
        let shard = Shard::try_new(shard, 2).expect("a shard");
        Shape::try_new_shard(dimensions, 1, shard, network).expect("a shape")
    }

    #[test]
    fn what_a_run_keeps_is_read_back() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = dir.path().join("state");
        let file = dir.path().join("kept-test.bin");
        fs::write(&file, b"x").expect("a file");
        let value = serde_json::json!({ "network": "ab", "events": { "next": 3 } });
        let part = shape(0xab, 0);
        keep_in(&state, &file, &part, &value).expect("kept");
        let identity = Identity::of(&file, &part).expect("the file is there");
        let found = find_kept(&state, &identity).expect("found");
        assert_eq!(found.1["kept"], value);
        assert_eq!(take_up_in(&state, &file, &part), Some(value));
        // Not for another part or another network, and not for a file that isn't there.
        assert_eq!(take_up_in(&state, &file, &shape(0xab, 1)), None);
        assert_eq!(take_up_in(&state, &file, &shape(0xac, 0)), None);
        assert_eq!(
            take_up_in(&state, &dir.path().join("none.bin"), &part),
            None
        );
    }

    #[test]
    fn what_a_run_kept_follows_a_file_that_is_moved() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = dir.path().join("state");
        let part = shape(7, 1);
        let value = |text: &str| serde_json::json!({ "events": text });
        let (a, b) = (dir.path().join("a.bin"), dir.path().join("b.bin"));
        fs::write(&a, b"a").expect("a file");
        fs::write(&b, b"b").expect("a file");
        keep_in(&state, &a, &part, &value("of a")).expect("kept");
        keep_in(&state, &b, &part, &value("of b")).expect("kept");

        // Renamed: the same file on disk under another path.
        let moved = dir.path().join("elsewhere");
        fs::create_dir(&moved).expect("a directory");
        let renamed = moved.join("renamed.bin");
        fs::rename(&a, &renamed).expect("renamed");
        let identity = Identity::of(&renamed, &part).expect("the file is there");
        let (under, found) = find_kept(&state, &identity).expect("found");
        assert_eq!(found["kept"], value("of a"));
        assert_ne!(
            under,
            state.join(identity.name()),
            "found under the old path"
        );
        // The monitor's side only reads; the run's makes it the file's own.
        assert_eq!(take_up_in(&state, &renamed, &part), Some(value("of a")));
        assert!(
            state.join(identity.name()).exists(),
            "kept under the new path"
        );
        assert!(!under.exists(), "and no longer under the old one");
        assert_eq!(take_up_in(&state, &b, &part), Some(value("of b")));

        // A copy is another file while the first is still there: it starts with nothing.
        let copy = dir.path().join("copy.bin");
        fs::copy(&b, &copy).expect("copied");
        assert_eq!(take_up_in(&state, &copy, &part), None);

        // Moved to another disk: a new file of the same name, and nothing at the old path.
        let other_disk = moved.join("b.bin");
        fs::copy(&b, &other_disk).expect("copied");
        fs::remove_file(&b).expect("removed");
        assert_eq!(take_up_in(&state, &other_disk, &part), Some(value("of b")));
        // Under another name it is not known to be that file.
        assert_eq!(take_up_in(&state, &copy, &part), None);
    }
}
