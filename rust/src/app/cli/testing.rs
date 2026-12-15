//! What the tests of this folder share.

use crate::domain::format::{Dimensions, Shape};

pub(super) fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

pub(super) fn shape(sizes: &[u32], edges: u64) -> Shape {
    Shape::try_new(Dimensions::try_new(sizes).unwrap(), edges).unwrap()
}
