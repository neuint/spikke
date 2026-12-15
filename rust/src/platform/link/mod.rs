//! The encrypted link between spikke programs on different machines.
//!
//! Both ends of a connection prove an Ed25519 key over TLS 1.3, and each accepts only the keys
//! it was given in its peers file: there is no certificate authority and no trust in names or
//! addresses. Over the connection go questions and their answers, one after the other, written
//! as a small subset of HTTP/1.1 (`GET`, or `POST` with a body; a status, a content type, a
//! length). Monitors only ask (`GET`); replicas of a run also send each other votes (`POST`).
//!
//! A connection is kept after an answer and used for the next question to the same machine, so
//! the handshake is paid once: the asking side keeps a few idle ones per peer (`MAX_IDLE`) for
//! a while (`IDLE_REUSE`), the answering side closes one nobody asked on for longer
//! (`IDLE_CLOSE`), or as soon as it is told to stop keeping them. A question on a kept
//! connection that turns out to be closed is asked again on a new one: every question on the
//! link may be asked twice (a vote counts once, a stop is a stop).
//!
//! No machine is special: every one has the same file of the others and can both ask and answer.
//!
//! Its modules:
//!
//! - `endpoint`: `Link`: this machine's end, its peers and its connections.
//! - `peer`: another machine: name, address, public key; the peers file.
//! - `pinned_keys`: whom a connection is accepted from.
//! - `http`: what travels over a connection: a question and its answer.
//! - `asking`: asking a peer, on a kept connection when there is one.
//! - `answering`: answering the peers that connect.

mod answering;
mod asking;
mod endpoint;
mod http;
mod peer;
mod pinned_keys;
#[cfg(test)]
mod testing;

pub use endpoint::Link;
pub use http::{Answer, Question};
pub use peer::{Peer, is_address, is_name, parse_peers};
