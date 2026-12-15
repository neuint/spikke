//! The space a graph's nodes live in: its sizes, the mixed-radix index of a position, and a
//! position as the bytes of an edge's "to".

use std::error::Error;
use std::fmt;
use std::str::FromStr;

use crate::domain::format::layout::{
    COORDINATE_BYTES, EDGE_INFO_BYTES, EDGE_VERSION_BYTES, MAX_DIMENSION_SIZE, MAX_DIMENSIONS,
};
use crate::platform::error;

/// A point of the space: one coordinate per dimension, dimension 0 first. Those of the
/// dimensions a space doesn't use are 0.
pub type Position = [u32; MAX_DIMENSIONS];

/// Size of each dimension of the space the nodes live in.
///
/// Construction checks that every size is in `1..=MAX_DIMENSION_SIZE` and that the node count
/// fits in `u64`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dimensions {
    sizes: [u32; MAX_DIMENSIONS],
}

impl Dimensions {
    /// Validates the sizes, dimension 0 first; missing dimensions get size 1. Any number of
    /// dimensions that a space of fewer than 2^64 nodes can have.
    pub fn try_new(sizes: &[u32]) -> error::Result<Dimensions> {
        if sizes.is_empty() {
            return Err("a space has at least one dimension".into());
        }
        if sizes.len() > MAX_DIMENSIONS {
            return Err(format!(
                "a space of {} dimensions: one of fewer than 2^64 nodes has at most 63 \
                 dimensions of 2 or more points, and a dimension of 1 point adds nothing, so \
                 {MAX_DIMENSIONS} is the most a file holds",
                sizes.len()
            )
            .into());
        }
        let mut all = [1; MAX_DIMENSIONS];
        all[..sizes.len()].copy_from_slice(sizes);
        if let Some(bad) = all
            .iter()
            .find(|&&size| size == 0 || size > MAX_DIMENSION_SIZE)
        {
            return Err(format!(
                "dimension size {bad} is outside 1..={MAX_DIMENSION_SIZE} (coordinates are 16-bit)"
            )
            .into());
        }
        let count: Option<u64> = all
            .iter()
            .try_fold(1u64, |count, &size| count.checked_mul(u64::from(size)));
        if count.is_none() {
            return Err(format!(
                "graph too large: a {sizes:?} space has 2^64 nodes or more ({} dimensions)",
                sizes.len()
            )
            .into());
        }
        Ok(Dimensions { sizes: all })
    }

    /// Size of each dimension, dimension 0 first.
    #[must_use]
    pub fn sizes(&self) -> [u32; MAX_DIMENSIONS] {
        self.sizes
    }

    /// The sizes without trailing dimensions of size 1: what the user gave as `SPACE`. At least
    /// one size.
    #[must_use]
    pub fn used_sizes(&self) -> &[u32] {
        let used = self
            .sizes
            .iter()
            .rposition(|&size| size != 1)
            .map_or(1, |last| last + 1);
        &self.sizes[..used]
    }

    /// How many dimensions the space uses: 1 to [`MAX_DIMENSIONS`], the length of
    /// [`Dimensions::used_sizes`]. An edge stores one coordinate for each.
    #[must_use]
    pub fn count(&self) -> u64 {
        self.used_sizes().len() as u64
    }

    /// Size of an edge's "to", the position of the node it leads to: a `u16` for each dimension
    /// the space uses.
    #[must_use]
    pub fn edge_to_bytes(&self) -> u64 {
        self.count() * COORDINATE_BYTES
    }

    /// Size of one edge record in bytes: version, "to" and info.
    #[must_use]
    pub fn edge_bytes(&self) -> u64 {
        EDGE_VERSION_BYTES + self.edge_to_bytes() + EDGE_INFO_BYTES
    }

    /// Number of nodes in the space: the product of the sizes.
    #[must_use]
    pub fn node_count(&self) -> u64 {
        self.sizes.iter().map(|&size| u64::from(size)).product()
    }

    /// Index of the node at `position`, the inverse of [`Dimensions::position`]; `None` when a
    /// coordinate is outside its dimension.
    ///
    /// `position` may be shorter than the space has dimensions: the coordinates it leaves out
    /// are 0.
    #[must_use]
    pub fn index_of(&self, position: &[u32]) -> Option<u64> {
        if position.len() > MAX_DIMENSIONS {
            return None;
        }
        let mut index = 0u64;
        let mut stride = 1u64;
        for (&coordinate, &size) in position.iter().zip(&self.sizes) {
            if coordinate >= size {
                return None;
            }
            index += u64::from(coordinate) * stride;
            // The whole space has fewer than 2^64 nodes, so only the stride past the last
            // dimension can overflow, and it is never used.
            stride = stride.wrapping_mul(u64::from(size));
        }
        Some(index)
    }

    /// Position of node `index`: its digits in mixed radix, dimension 0 the least significant.
    ///
    /// # Panics
    ///
    /// If `index` is not below [`Dimensions::node_count`].
    #[must_use]
    pub fn position(&self, index: u64) -> Position {
        assert!(
            index < self.node_count(),
            "node {index} is outside a space of {} nodes",
            self.node_count()
        );
        let mut rest = index;
        let mut position = [0; MAX_DIMENSIONS];
        for (coordinate, &size) in position.iter_mut().zip(&self.sizes) {
            *coordinate = (rest % u64::from(size)) as u32;
            rest /= u64::from(size);
        }
        position
    }
}

/// Parses sizes separated by `x`, dimension 0 first: `1000` or `64x64x16`.
impl FromStr for Dimensions {
    type Err = Box<dyn Error>;

    fn from_str(text: &str) -> error::Result<Dimensions> {
        let mut sizes: Vec<u32> = Vec::new();
        for part in text.split(['x', 'X']) {
            let size: u32 = part.parse().map_err(|_| {
                format!(
                    "a space is sizes joined by 'x', one for each dimension, like 1000 or \
                     64x64x16, got '{text}'"
                )
            })?;
            sizes.push(size);
        }
        Dimensions::try_new(&sizes)
    }
}

/// Formats as the sizes joined by `x`, without trailing dimensions of size 1: `64x64x16`.
impl fmt::Display for Dimensions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (k, size) in self.used_sizes().iter().enumerate() {
            if k > 0 {
                write!(f, "x")?;
            }
            write!(f, "{size}")?;
        }
        Ok(())
    }
}

/// Decodes a position stored as one little-endian `u16` per dimension the space uses, as in an
/// edge's "to": `bytes` holds 2 bytes for each. The other coordinates are 0.
///
/// # Panics
///
/// If `bytes` isn't 2 bytes for each of 1 to [`MAX_DIMENSIONS`] dimensions.
#[must_use]
pub fn decode_position(bytes: &[u8]) -> Position {
    assert!(
        bytes.len().is_multiple_of(2) && (1..=MAX_DIMENSIONS).contains(&(bytes.len() / 2)),
        "a position takes 2 bytes for each of 1 to {MAX_DIMENSIONS} dimensions, got {}",
        bytes.len()
    );
    let mut position = [0; MAX_DIMENSIONS];
    for (coordinate, pair) in position.iter_mut().zip(bytes.chunks_exact(2)) {
        *coordinate = u32::from(u16::from_le_bytes([pair[0], pair[1]]));
    }
    position
}

/// Encodes the first `bytes.len() / 2` coordinates of `position` as little-endian `u16`s into
/// `bytes`: one for each dimension the space uses.
///
/// # Panics
///
/// If `bytes` isn't 2 bytes for each of 1 to [`MAX_DIMENSIONS`] dimensions, a stored coordinate
/// exceeds `u16`, or a coordinate that isn't stored isn't 0.
pub fn encode_position(position: &[u32], bytes: &mut [u8]) {
    assert!(
        bytes.len().is_multiple_of(2) && (1..=MAX_DIMENSIONS).contains(&(bytes.len() / 2)),
        "a position takes 2 bytes for each of 1 to {MAX_DIMENSIONS} dimensions, got {}",
        bytes.len()
    );
    assert!(
        position.iter().skip(bytes.len() / 2).all(|&c| c == 0),
        "{position:?} doesn't fit in {} coordinates",
        bytes.len() / 2
    );
    for (&coordinate, pair) in position.iter().zip(bytes.chunks_exact_mut(2)) {
        let coordinate = u16::try_from(coordinate).expect("coordinates are below 65 536");
        pair.copy_from_slice(&coordinate.to_le_bytes());
    }
}

#[cfg(test)]
mod tests;
