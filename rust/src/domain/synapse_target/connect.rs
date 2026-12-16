//! A synapse a neuron asked to add with `connect`, and the part its destination is in.

use std::ops::Range;

use crate::platform::error;

/// Words of one record of the GPU's connect outbox in a space that uses `dimensions` dimensions:
/// a word per coordinate of the destination, and the index in the file of the node that asked
/// (`CONNECT_RECORD_SIZE` in `shaders/core/constants.wesl`). The host takes each as a [`Connect`].
#[must_use]
pub fn connect_record_words(dimensions: u64) -> u64 {
    dimensions + 1
}

/// A synapse seen from its target: `source` leads to `to`, both indices in the space. The field
/// order makes `Ord` the order they are appended in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Connect {
    pub source: u64,
    pub to: u64,
}

/// Splits `connects` by the shard whose node range holds the target, each part sorted by `Ord`.
/// Equal connects keep their arrival order.
pub fn route_connects(
    connects: &[Connect],
    ranges: &[Range<u64>],
) -> error::Result<Vec<Vec<Connect>>> {
    let mut parts: Vec<Vec<Connect>> = vec![Vec::new(); ranges.len()];
    for connect in connects {
        let Some(shard) = ranges.iter().position(|range| range.contains(&connect.to)) else {
            return Err(format!("node {} is in no shard", connect.to).into());
        };
        parts[shard].push(*connect);
    }
    for part in &mut parts {
        part.sort();
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_connects_sorts_per_shard_by_source() {
        let connects = [
            Connect { source: 4, to: 0 },
            Connect { source: 0, to: 4 },
            Connect { source: 2, to: 1 },
            Connect { source: 4, to: 3 },
            Connect { source: 1, to: 0 },
        ];
        let parts = route_connects(&connects, &[0..2, 2..5]).unwrap();
        let pairs = |part: &Vec<Connect>| -> Vec<(u64, u64)> {
            part.iter().map(|c| (c.source, c.to)).collect()
        };
        assert_eq!(pairs(&parts[0]), [(1, 0), (2, 1), (4, 0)]);
        assert_eq!(pairs(&parts[1]), [(0, 4), (4, 3)]);
    }

    #[test]
    fn route_connects_refuses_a_target_outside_every_shard() {
        let connects = [Connect { source: 0, to: 5 }];
        assert!(route_connects(&connects, &[0..2, 2..5]).is_err());
    }
}
