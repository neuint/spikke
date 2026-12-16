//! The listening socket and its clients: what they sent, waiting for the run to take it, and
//! the newest message for them.

use std::mem;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::platform::error;
use crate::platform::websocket::connection;

/// The most clients at once: one more is closed as it connects.
pub(super) const MAX_CLIENTS: usize = 64;

/// How long the accepting thread sleeps when nobody connects, and so how long a hub takes to
/// notice it is dropped.
const ACCEPT_POLL: Duration = Duration::from_millis(10);

/// Makes the message a client gets when it connects.
pub type Greeting = Box<dyn Fn() -> String + Send + Sync>;

/// Reads what a client sent: the items it holds, or the text to answer it with.
pub type Parse<T> = Box<dyn Fn(&str) -> Result<Vec<T>, String> + Send + Sync>;

/// What the hub's threads share.
pub(super) struct Shared<T> {
    pub(super) stop: AtomicBool,
    pub(super) clients: AtomicUsize,
    pub(super) greeting: Greeting,
    pub(super) parse: Parse<T>,
    /// What the clients sent since the run last took it.
    pub(super) received: Mutex<Vec<T>>,
    /// The newest message for the clients, numbered from 1; 0 is none yet.
    pub(super) newest: Mutex<(u64, Arc<str>)>,
}

impl<T> Shared<T> {
    /// The newest message and its number.
    pub(super) fn newest(&self) -> (u64, Arc<str>) {
        self.newest
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Keeps `items` until the run takes them.
    pub(super) fn keep(&self, items: Vec<T>) {
        let mut received = self.received.lock().unwrap_or_else(PoisonError::into_inner);
        received.extend(items);
    }
}

/// A WebSocket server: clients connect to it while the run goes on.
pub struct Hub<T: Send + 'static> {
    address: SocketAddr,
    shared: Arc<Shared<T>>,
    accepting: Option<JoinHandle<()>>,
}

impl<T: Send + 'static> Hub<T> {
    /// Listens on `address`: a client gets `greeting` when it connects, and what it sends is
    /// read by `parse`.
    pub fn listen(
        address: SocketAddr,
        greeting: Greeting,
        parse: Parse<T>,
    ) -> error::Result<Hub<T>> {
        let listener =
            TcpListener::bind(address).map_err(|e| format!("listening on ws://{address}: {e}"))?;
        let address = listener
            .local_addr()
            .map_err(|e| format!("listening on ws://{address}: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("listening on ws://{address}: {e}"))?;
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            clients: AtomicUsize::new(0),
            greeting,
            parse,
            received: Mutex::new(Vec::new()),
            newest: Mutex::new((0, Arc::from(""))),
        });
        let accepting = {
            let shared = Arc::clone(&shared);
            thread::spawn(move || accept(&listener, &shared))
        };
        Ok(Hub {
            address,
            shared,
            accepting: Some(accepting),
        })
    }

    /// Where the hub listens: the port it was given, or the one it got for port 0.
    #[must_use]
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// What the clients sent since the last call, in the order it arrived.
    #[must_use]
    pub fn take(&self) -> Vec<T> {
        let mut received = self
            .shared
            .received
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        mem::take(&mut *received)
    }

    /// Makes `message` the newest: every client gets it next, in place of any it hasn't got
    /// yet.
    pub fn send(&self, message: String) {
        let mut newest = self
            .shared
            .newest
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *newest = (newest.0 + 1, Arc::from(message));
    }
}

impl<T: Send + 'static> Drop for Hub<T> {
    /// Closes every client and stops listening.
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(accepting) = self.accepting.take() {
            // A thread that panicked has nothing left to close.
            let _ = accepting.join();
        }
    }
}

/// Accepts clients until the hub is dropped, then waits for every client's thread to close.
fn accept<T: Send + 'static>(listener: &TcpListener, shared: &Arc<Shared<T>>) {
    let mut threads: Vec<JoinHandle<()>> = Vec::new();
    while !shared.stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                threads.retain(|thread| !thread.is_finished());
                if let Some(thread) = start_client(stream, shared) {
                    threads.push(thread);
                }
            }
            Err(_) => thread::sleep(ACCEPT_POLL),
        }
    }
    for thread in threads {
        let _ = thread.join();
    }
}

/// Starts the thread of the client of `stream`, unless there are as many as there may be.
fn start_client<T: Send + 'static>(
    stream: TcpStream,
    shared: &Arc<Shared<T>>,
) -> Option<JoinHandle<()>> {
    if shared.clients.fetch_add(1, Ordering::Relaxed) >= MAX_CLIENTS {
        shared.clients.fetch_sub(1, Ordering::Relaxed);
        return None;
    }
    let shared = Arc::clone(shared);
    Some(thread::spawn(move || {
        connection::serve(stream, &shared);
        shared.clients.fetch_sub(1, Ordering::Relaxed);
    }))
}

#[cfg(test)]
mod tests;
