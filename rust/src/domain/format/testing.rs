//! What the tests of this folder share.

use crate::domain::format::dimensions::Dimensions;
use crate::domain::format::header::{Header, Status};
use crate::domain::format::layout::HEADER_LEN;
use crate::domain::format::shape::Shape;
use crate::domain::synapse_target::heads_bytes;

/// A 7 × 11 × 13 space: 1001 nodes.
pub(super) fn space() -> Dimensions {
    Dimensions::try_new(&[7, 11, 13]).expect("valid dimensions")
}

pub(super) fn valid_bytes() -> ([u8; HEADER_LEN], u64) {
    let shape = Shape::try_new(space(), 3).expect("valid shape");
    let header = Header {
        shape,
        status: Status::Complete,
        tick: 0,
        targets: heads_bytes(shape.nodes),
    };
    (header.encode(), header.file_len())
}
