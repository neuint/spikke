//! What the tests of this folder share.

use crate::domain::edit::Edit;
use crate::domain::format::{Dimensions, Shape};

/// Where the node section starts.
pub(super) const HEADER: usize = crate::domain::format::HEADER_BYTES as usize;

/// 7 × 11 × 13 = 1001 nodes, 3 edges per node.
pub(super) fn shape() -> Shape {
    Shape::try_new(Dimensions::try_new(&[7, 11, 13]).unwrap(), 3).expect("shape")
}

/// Non-zero bytes that differ from one position to the next.
pub(super) fn pattern(len: u64, seed: u64) -> Vec<u8> {
    (0..len)
        .map(|k| ((k * 31 + seed) % 251 + 1) as u8)
        .collect()
}

/// An edit of synapse `index` of node `source` that sets its info to `value` and four zeros.
pub(super) fn edit_of(source: u64, index: u32, requester: u64, value: u8) -> Edit {
    Edit {
        source,
        index,
        requester,
        k: 0,
        info: Some([value, 0, 0, 0, 0]),
        destination: None,
    }
}
