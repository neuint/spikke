//! `spikke SPACE EDGES [OUT]`: creates a graph file, every record as the model and the set-up
//! files make it, and the incoming lists of its nodes. `spikke create NETWORK` creates the
//! shard files a network file describes, each the same way.
//!
//! In reading order:
//!
//! - `from_network`: `create NETWORK`: which shards, where, and with what, then a new file each.
//! - `new_file`: the command: checks, the plan, the lists, then the records.
//! - `lists`: the incoming lists of the new file, from where every synapse of the space leads.
//! - `fill`: the records: in RAM and then written, or chunk by chunk into the file.

mod fill;
mod from_network;
mod lists;
mod new_file;

pub use from_network::create_from;
pub use new_file::create;
