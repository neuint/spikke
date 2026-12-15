//! The questions a replica answers: those of the other replicas over the link (`/replica/…`),
//! those it passes on for them, and those of the monitor on its machine.
//!
//! Its modules:
//!
//! - `accept`: the socket the other replicas connect to.
//! - `respond`: the answer to one question of another replica.
//! - `pieces`: a result served a piece at a time.
//! - `relay`: a question passed on for a replica that can't reach another.
//! - `for_monitor`: what the monitor of this machine is answered. Only reads.

mod accept;
mod for_monitor;
mod pieces;
mod relay;
mod respond;

pub use accept::accept;
pub use pieces::PIECE_BYTES;
pub use relay::RELAY;
