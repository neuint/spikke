//! The Unix socket a run answers the monitor of its machine on, and the monitor's side of it.

use std::fs::{self, DirBuilder};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use crate::engine::live::paths;
use crate::engine::live::reply::{Kind, Reply};

/// How long either side waits for the other's bytes.
const TIMEOUT: Duration = Duration::from_secs(5);

/// How often a listener looks for a connection and for the end of the run.
const POLL: Duration = Duration::from_millis(20);

/// The longest request line and the largest body taken.
const MAX_LINE: u64 = 256;

pub(super) const MAX_BODY: u64 = 1 << 21;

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
        let path =
            paths::socket_path(file).ok_or_else(|| io::Error::other("the file has no path"))?;
        let directory = paths::directory();
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&directory)?;
        if !paths::private(&directory) {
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
    let path = paths::socket_path(file)?;
    if !paths::private(&paths::directory()) {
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
