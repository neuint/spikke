//! What the binary does, one module a command. A command checks what it was asked, plans, says
//! what it will do, and then drives the `engine`; the rules it follows are those of `domain`.
//! No command calls another.
//!
//! Its modules:
//!
//! - `create`: `spikke SPACE EDGES [OUT]`, a new graph file, and `spikke create NETWORK`, the
//!   shard files a network file describes.
//! - `ticks`: `spikke PATH… --ticks N`, ticks of one file in place, or of all the parts of a
//!   network together.
//! - `replica`: `spikke run NETWORK`, one replica of a run of several processes, and `spikke
//!   sync NETWORK`.
//! - `digest`: `spikke digest PATH…`, a hash of a network's state. Only reads.
//! - `monitor`: `spikke monitor PATH…`, the web page over graph files. Only reads.
//! - `key`: `spikke key new|show FILE`, a machine's key pair.

pub mod create;
pub mod digest;
pub mod key;
pub mod monitor;
pub mod replica;
pub mod ticks;
