//! A WebSocket server on this machine for clients that come and go while a run goes on: what
//! they send is parsed and kept until the run takes it, and the run's newest message goes to
//! every client. Nothing here ever waits for a client: one that is slow misses messages.
//!
//! - `hub`: `Hub`, the listening socket and the clients: what they sent, and the newest
//!   message for them.
//! - `connection`: one client, on a thread of its own: the handshake, then its messages in and
//!   the newest message out.
//! - `origin`: which pages a browser may connect from: those of this machine.

mod connection;
mod hub;
mod origin;

pub use hub::{Greeting, Hub, Parse};
