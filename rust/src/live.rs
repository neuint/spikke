//! The view of a running replica for the monitor on the same machine: a Unix socket the replica
//! answers on while it holds its file, since the monitor can't read a file a run has locked.
//!
//! The socket is named after the file (a hash of its full path), in a directory only this user
//! can enter, so the monitor finds the replica that holds a file without a list of what runs.
//! Each connection carries one request, a line of text, and its answer: a line with the status
//! (as HTTP numbers them), the kind of the body and its length, then the body.
//!
//! Every request reads. There is none that changes a replica or its file, and a replica answers
//! from what its threads share: the monitor never makes a run wait.
//!
//! A run also keeps a small file (`keep`, `kept`, `take_up`) with what the monitor can't get
//! from the graph file once the run is over: its traffic by the minute and its events. The run
//! writes it, the monitor only reads it, and the next run of the file goes on from it. It is in
//! the user's state directory, so it is there after a reboot, and it is named after the part
//! of the network the file holds and the file's path, with what the file is on disk inside,
//! so it is found again for a file that was moved.

use std::env;
use std::fs::{self, DirBuilder};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use serde_json::Value;

use crate::digest;
use crate::format::Shape;

/// The directory of the sockets, in place of the one in the temporary directory.
const DIRECTORY: &str = "SPIKKE_RUN_DIR";
/// The directory of what runs keep for afterwards, in place of the user's state directory
/// (and of [`DIRECTORY`], which names that one too when this isn't given).
const KEPT_DIRECTORY: &str = "SPIKKE_STATE_DIR";
/// How long either side waits for the other's bytes.
const TIMEOUT: Duration = Duration::from_secs(5);
/// How often a listener looks for a connection and for the end of the run.
const POLL: Duration = Duration::from_millis(20);
/// The longest request line and the largest body taken.
const MAX_LINE: u64 = 256;
const MAX_BODY: u64 = 1 << 21;
/// How long what a run kept for the monitor stays after it was last written.
const KEPT_FOR: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// What a body is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A JSON value.
    Json,
    /// Bytes of records.
    Bytes,
}

/// A replica's answer to one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// 200, or why not, as HTTP numbers it.
    pub status: u16,
    /// What `body` is.
    pub kind: Kind,
    /// The answer.
    pub body: Vec<u8>,
}

impl Reply {
    /// A JSON answer.
    #[must_use]
    pub fn json(status: u16, value: &Value) -> Reply {
        Reply {
            status,
            kind: Kind::Json,
            body: value.to_string().into_bytes(),
        }
    }

    /// A refusal with its reason, in the shape the monitor gives errors in.
    #[must_use]
    pub fn error(status: u16, message: &str) -> Reply {
        Reply::json(status, &serde_json::json!({ "error": message }))
    }

    /// Bytes of records.
    #[must_use]
    pub fn bytes(body: Vec<u8>) -> Reply {
        Reply {
            status: 200,
            kind: Kind::Bytes,
            body,
        }
    }
}

/// The directory the sockets are in.
fn directory() -> PathBuf {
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
fn private(directory: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(directory).is_ok_and(|about| about.permissions().mode() & 0o077 == 0)
}

/// Where the replica that holds `file` listens, if the file exists.
fn socket_path(file: &Path) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let full = fs::canonicalize(file).ok()?;
    let hash = digest::sha256(&[b"spikke live 1", full.as_os_str().as_bytes()]);
    Some(directory().join(format!("{}.sock", digest::hex(&hash[..8]))))
}

/// The directory of what runs keep for afterwards. It outlives a reboot, unlike the sockets'.
fn kept_directory() -> PathBuf {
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
        let hash = digest::sha256(&[b"spikke kept 1", self.path.as_os_str().as_bytes()]);
        format!("{}{}.kept", self.part, digest::hex(&hash[..8]))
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
    if !private(directory) {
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
    if !private(directory) {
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
    let directory = kept_directory();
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
    let (_, mut whole) = find_kept(&kept_directory(), &identity)?;
    Some(whole["kept"].take())
}

/// What the last run of `file` kept, for the run that holds the file now to go on from. What
/// was kept for a file that was moved since becomes what is kept for it where it is now.
#[must_use]
pub fn take_up(file: &Path, shape: &Shape) -> Option<Value> {
    take_up_in(&kept_directory(), file, shape)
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

/// The socket of the replica that holds one file. Dropping it removes the socket.
pub struct Listener {
    socket: UnixListener,
    path: PathBuf,
}

impl Listener {
    /// Opens the socket of the replica that holds `file`. The caller holds the file's lock, so
    /// a socket already there was left by a run that ended without cleaning up.
    pub fn open(file: &Path) -> io::Result<Listener> {
        use std::os::unix::fs::DirBuilderExt;
        let path = socket_path(file).ok_or_else(|| io::Error::other("the file has no path"))?;
        let directory = directory();
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&directory)?;
        if !private(&directory) {
            return Err(io::Error::other(format!(
                "{} can be entered by other users",
                directory.display()
            )));
        }
        match fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let socket = UnixListener::bind(&path)?;
        socket.set_nonblocking(true)?;
        Ok(Listener { socket, path })
    }

    /// Answers requests with `answer`, one at a time, until `stop` is set.
    pub fn serve(&self, stop: &AtomicBool, answer: impl Fn(&str) -> Reply) {
        while !stop.load(Ordering::SeqCst) {
            match self.socket.accept() {
                // A monitor that went away mid-request is nobody's problem.
                Ok((stream, _)) => drop(respond(stream, &answer)),
                Err(_) => thread::sleep(POLL),
            }
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // Best effort: a socket left behind is removed by the next run of the file.
        let _ = fs::remove_file(&self.path);
    }
}

fn respond(stream: UnixStream, answer: &impl Fn(&str) -> Reply) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let mut line = String::new();
    BufReader::new(&stream)
        .take(MAX_LINE)
        .read_line(&mut line)?;
    let reply = answer(line.trim_end());
    let kind = match reply.kind {
        Kind::Json => "json",
        Kind::Bytes => "bytes",
    };
    let mut stream = &stream;
    writeln!(stream, "{} {kind} {}", reply.status, reply.body.len())?;
    stream.write_all(&reply.body)
}

/// Asks the replica that holds `file` for `request`. `None` when no replica holds it; an error
/// when one does and gave no whole answer.
#[must_use]
pub fn ask(file: &Path, request: &str) -> Option<io::Result<Reply>> {
    let path = socket_path(file)?;
    if !private(&directory()) {
        return None;
    }
    // No socket, or one nobody listens on: no replica.
    let stream = UnixStream::connect(path).ok()?;
    Some(exchange(&stream, request))
}

fn exchange(stream: &UnixStream, request: &str) -> io::Result<Reply> {
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let mut writer = stream;
    writeln!(writer, "{request}")?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    (&mut reader).take(MAX_LINE).read_line(&mut line)?;
    let bad = || io::Error::other("the replica's answer can't be read");
    let mut parts = line.split_whitespace();
    let status: u16 = parts.next().and_then(|s| s.parse().ok()).ok_or_else(bad)?;
    let kind = match parts.next() {
        Some("json") => Kind::Json,
        Some("bytes") => Kind::Bytes,
        _ => return Err(bad()),
    };
    let length: u64 = parts.next().and_then(|s| s.parse().ok()).ok_or_else(bad)?;
    if length > MAX_BODY {
        return Err(bad());
    }
    let mut body = vec![0u8; length as usize];
    reader.read_exact(&mut body)?;
    Ok(Reply { status, kind, body })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(network: u64, shard: u32) -> Shape {
        use crate::format::{Dimensions, Shard};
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

    #[test]
    fn a_file_nobody_holds_has_no_replica() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let file = dir.path().join("g.bin");
        assert!(ask(&file, "status").is_none(), "the file doesn't exist");
        fs::write(&file, b"x").expect("writing the file");
        assert!(ask(&file, "status").is_none(), "no socket");
    }

    #[test]
    fn a_listener_answers_until_it_is_dropped() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let file = dir.path().join("g.bin");
        fs::write(&file, b"x").expect("writing the file");
        let listener = Listener::open(&file).expect("opening the socket");
        // A second one for the same file replaces the first, as after a crash.
        drop(listener);
        let listener = Listener::open(&file).expect("opening the socket again");
        let stop = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                listener.serve(&stop, |request| match request {
                    "status" => Reply::json(200, &serde_json::json!({ "tick": 7 })),
                    "bytes" => Reply::bytes(vec![1, 2, 3]),
                    _ => Reply::error(400, "no such request"),
                });
            });
            let status = ask(&file, "status").expect("a replica").expect("an answer");
            assert_eq!((status.status, status.kind), (200, Kind::Json));
            assert_eq!(status.body, br#"{"tick":7}"#);
            let bytes = ask(&file, "bytes").expect("a replica").expect("an answer");
            assert_eq!((bytes.kind, bytes.body), (Kind::Bytes, vec![1, 2, 3]));
            let other = ask(&file, "write").expect("a replica").expect("an answer");
            assert_eq!(other.status, 400);
            stop.store(true, Ordering::SeqCst);
        });
        drop(listener);
        assert!(ask(&file, "status").is_none(), "the socket is gone");
    }
}
