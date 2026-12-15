//! On-disk graph file format, version 9.
//!
//! A file is a 360-byte header followed by the node section, the edge section and the inbox
//! section and the `synapseTarget` section, back to back with no padding. All integers are little-endian.
//!
//! Header layout:
//!
//! | Bytes   | Field                                     |
//! |---------|-------------------------------------------|
//! | 0..8    | magic `SPIKKEGR`                          |
//! | 8..12   | version (`9`)                             |
//! | 12..16  | status (`0` complete, `1` being written)  |
//! | 16..24  | node count of this file                   |
//! | 24..32  | edges per node                            |
//! | 32..36  | node record size (17)                     |
//! | 36..40  | edge record size (`6 + 2·D`)              |
//! | 40..44  | `D`: dimensions the space uses, 1 to 64   |
//! | 44..52  | hash of the set-up files, 0 without any   |
//! | 52..60  | length of the `synapseTarget` section     |
//! | 60..64  | shard index                               |
//! | 64..68  | shard count                               |
//! | 68..72  | channels: inbox values per node           |
//! | 72..80  | network id                                |
//! | 80..88  | ticks run so far                          |
//! | 88..96  | first node of this file, in the space     |
//! | 96..104 | hash of the model's source                |
//! | 104..360 | size of each of 64 dimensions, `u32`; 1 past the first `D` |
//!
//! A file holds one part (shard) of a network: a run of consecutive nodes of the space, from the
//! first node its header names. The shards of a network follow each other in shard order, from
//! node 0 to the end of the space, and each holds at least one node. In the equal split, which
//! `--shard K/N` makes, shard `k` of `n` holds the nodes `total · k / n .. total · (k + 1) / n`,
//! where `total` is the product of the dimension sizes. A whole network in one file is shard 0
//! of 1. Files with the same network id are parts of the same network.
//!
//! Nodes live in a space of up to [`MAX_DIMENSIONS`] dimensions: node `i` is at the position whose
//! coordinates are the digits of `i` in mixed radix, dimension 0 the least significant (see
//! [`Dimensions::position`]). The file's record `r` is node `first + r`, `first` being the shard's
//! first node, and edge `j` of that node is record `r · edges_per_node + j` of the edge section. Neither record stores where it is: a node's position and an edge's source node
//! ("from") follow from their indices.
//!
//! | Record | Bytes  | Field                                                       |
//! |--------|--------|-------------------------------------------------------------|
//! | node   | 0      | version                                                     |
//! | node   | 1..17  | info                                                        |
//! | edge   | 0      | version                                                     |
//! | edge   | 1..1+2D | "to": position of the node it leads to, a `u16` per dimension |
//! | edge   | then 5 | info                                                        |
//!
//! The inbox section holds what the nodes were sent in the last tick and haven't read yet:
//! `channels` little-endian `i32` values per node, in node order. A new file's inboxes are zero.
//!
//! `D` is the number of dimensions the space uses ([`Dimensions::count`]): an edge stores a
//! coordinate only for those, so an edge record takes `6 + 2·D` bytes: 8 in a line, 12 in a
//! 3-dimensional space, 26 in a 10-dimensional one. The coordinates of the dimensions it doesn't
//! store are 0.
//!
//! The number of dimensions has no limit of its own. A space holds fewer than 2^64 nodes, so it
//! has at most 63 dimensions of 2 or more points; [`MAX_DIMENSIONS`] is the room the header has,
//! one more than that, and a dimension of one point adds nothing to a space.
//!
//! Its modules:
//!
//! - `layout`: the sizes and offsets of the file.
//! - `dimensions`: the space: its sizes, and positions as indices.
//! - `shard`: which part of a network a file holds, and the nodes it may hold.
//! - `shape`: the shape of a file, and where each section is.
//! - `header`: the 360-byte header: encoding, decoding, validation.
//! - `format_error`: why a header is refused.

mod dimensions;
mod format_error;
mod header;
mod layout;
mod shape;
mod shard;
#[cfg(test)]
mod testing;

pub use dimensions::{Dimensions, Position, decode_position, encode_position};
pub use header::{Header, Status};
#[cfg(test)]
pub use layout::{COORDINATE_BYTES, MAX_DIMENSIONS, NODE_INFO_BYTES, NODE_VERSION_BYTES};
pub use layout::{
    EDGE_INFO_BYTES, EDGE_VERSION_BYTES, HEADER_BYTES, INBOX_VALUE_BYTES, MAX_CHANNELS, NODE_BYTES,
    TARGETS_OFFSET, TICK_OFFSET,
};
pub use shape::Shape;
pub use shard::{Shard, tiling_break};
