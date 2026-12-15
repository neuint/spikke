//! What the tests of this folder share.

use crate::domain::format::{Dimensions, Shape};
use crate::domain::synapse_target::heads_bytes;

pub(super) fn shape() -> Shape {
    Shape::try_new(Dimensions::try_new(&[7, 11, 13]).unwrap(), 3).expect("valid shape")
}

/// The section of a new file: empty lists.
pub(super) fn targets_of(shape: Shape) -> u64 {
    heads_bytes(shape.nodes)
}
