//! The socket peers connect to (`--listen`): each connection on a thread of its own, and only
//! `GET` answered.

use std::io;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, Scope};

use crate::commands::monitor::Monitor;
use crate::commands::monitor::serve::POLL;
use crate::platform::link::{Answer, Link};

/// The most peer connections served at once; further ones are closed unanswered, so peers
/// can't make this machine start threads without bound.
const MAX_PEER_CONNECTIONS: usize = 32;

/// Accepts peer connections until `stop` is raised, answering each on its own thread.
pub(super) fn accept_peers<'scope>(
    scope: &'scope Scope<'scope, '_>,
    socket: &'scope TcpListener,
    link: &'scope Link,
    monitor: &'scope Monitor,
    stop: &'scope AtomicBool,
) {
    static OPEN: AtomicUsize = AtomicUsize::new(0);
    while !stop.load(Ordering::SeqCst) {
        let stream = match socket.accept() {
            Ok((stream, _)) => stream,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(POLL);
                continue;
            }
            // A connection that failed while being accepted is the caller's loss, not ours.
            Err(_) => continue,
        };
        if OPEN.fetch_add(1, Ordering::SeqCst) >= MAX_PEER_CONNECTIONS {
            OPEN.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        scope.spawn(move || {
            // A caller without a listed key, or one that went away, is not an error of ours.
            let keep = || {
                !stop.load(Ordering::SeqCst)
                    && OPEN.load(Ordering::SeqCst) <= MAX_PEER_CONNECTIONS / 2
            };
            let _ = answer_peer(stream, link, monitor, &keep);
            OPEN.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

/// Answers the questions of one peer connection with what the monitor says about this machine's own files.
fn answer_peer(
    stream: TcpStream,
    link: &Link,
    monitor: &Monitor,
    keep: &dyn Fn() -> bool,
) -> io::Result<()> {
    // The listener doesn't block, and on some systems an accepted socket inherits that.
    stream.set_nonblocking(false)?;
    link.answer(stream, keep, |url| {
        let response = monitor.respond_peer(url);
        Answer {
            status: response.status,
            content_type: response.content_type.to_string(),
            body: response.body,
        }
    })
}
