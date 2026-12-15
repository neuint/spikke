//! The socket the other replicas connect to: each connection on a thread of its own.

use std::io;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread::{self, Scope};
use std::time::Duration;

use crate::commands::replica::shared::Shared;

/// The most connections served at once.
const MAX_CONNECTIONS: usize = 64;

/// Accepts connections until `stop` is raised, answering each on a thread of its own.
pub fn accept<'scope>(
    scope: &'scope Scope<'scope, '_>,
    socket: &'scope TcpListener,
    shared: &'scope Shared,
    stop: &'scope AtomicBool,
    open: &'scope Mutex<usize>,
) {
    while !stop.load(Ordering::SeqCst) {
        let stream = match socket.accept() {
            Ok((stream, _)) => stream,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(2));
                continue;
            }
            Err(_) => continue,
        };
        {
            let mut open = open.lock().unwrap_or_else(PoisonError::into_inner);
            if *open >= MAX_CONNECTIONS {
                continue;
            }
            *open += 1;
        }
        scope.spawn(move || {
            // A connection is kept for the next question while the run goes on and there is
            // room for new callers.
            let keep = || {
                !stop.load(Ordering::SeqCst)
                    && *open.lock().unwrap_or_else(PoisonError::into_inner) <= MAX_CONNECTIONS / 2
            };
            // A caller without a listed key, or one that went away, is not an error of ours.
            let _ = answer(stream, shared, &keep);
            *open.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        });
    }
}

fn answer(stream: TcpStream, shared: &Shared, keep: &dyn Fn() -> bool) -> io::Result<()> {
    // The listener doesn't block, and on some systems an accepted socket inherits that.
    stream.set_nonblocking(false)?;
    // Who may ask is the manifest's to say, as it is when the connection comes.
    let members = shared.members();
    members
        .link
        .answer_questions(stream, keep, |question| shared.respond(&question))
}
