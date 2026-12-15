//! The shards of a network as its file gives them: the nodes each holds, from the sizes written,
//! and the network id that follows from them when the file names none.

use std::ops::Range;

use crate::domain::format::Dimensions;
use crate::platform::error;
use crate::platform::hash;

/// The node range of every shard of a space of `total` nodes, in shard order. `sizes[k]` is the
/// node count of shard `k`, or `None` for a shard that takes its share of what the others leave:
/// those split it equally, in their order, by the rule of the equal split (`Shard::nodes`).
///
/// Refuses sizes no space can hold: a shard of no nodes, sizes that don't add up to `total`, and
/// fewer nodes left than shards to share them.
pub(super) fn ranges(total: u64, sizes: &[Option<u64>]) -> error::Result<Vec<Range<u64>>> {
    if sizes.is_empty() {
        return Err("a network has at least one shard".into());
    }
    if let Some(empty) = sizes.iter().position(|size| *size == Some(0)) {
        return Err(
            format!("shard {empty} would hold no neurons: every shard holds at least 1").into(),
        );
    }
    // In u128, so sizes that pass 2^64 together are a sum too large, not an overflow.
    let given: u128 = sizes.iter().flatten().map(|size| u128::from(*size)).sum();
    if given > u128::from(total) {
        return Err(format!("the shards hold {given} neurons and the space has {total}").into());
    }
    let rest: u64 = total - u64::try_from(given).expect("at most `total`, which fits in u64");
    let open: u64 = sizes.iter().filter(|size| size.is_none()).count() as u64;
    if open == 0 && rest != 0 {
        return Err(format!(
            "the shards hold {given} neurons and the space has {total}: they must add up to it \
             (a shard without `neurons` takes what is left)"
        )
        .into());
    }
    if rest < open {
        return Err(format!(
            "{rest} neurons are left for {open} shard(s) without `neurons`: every shard holds at \
             least 1"
        )
        .into());
    }
    // What the first `k` of the shards without a size hold together: the equal split of `rest`.
    let shared = |k: u64| -> u64 {
        let nodes = u128::from(rest) * u128::from(k) / u128::from(open);
        u64::try_from(nodes).expect("at most `rest`, which fits in u64")
    };
    let mut ranges: Vec<Range<u64>> = Vec::with_capacity(sizes.len());
    let (mut start, mut sharing): (u64, u64) = (0, 0);
    for size in sizes {
        let nodes: u64 = match size {
            Some(nodes) => *nodes,
            None => {
                sharing += 1;
                shared(sharing) - shared(sharing - 1)
            }
        };
        ranges.push(start..start + nodes);
        start += nodes;
    }
    Ok(ranges)
}

/// The id of a network whose file names none: it follows from the space, the edges per node and
/// the node count of every shard, so machines that create their shards from the same file make
/// parts of one network.
pub(super) fn derived_network(
    dimensions: Dimensions,
    edges_per_node: u64,
    ranges: &[Range<u64>],
) -> u64 {
    let sizes: Vec<String> = dimensions.used_sizes().iter().map(u32::to_string).collect();
    let mut text = format!("spikke network 1\n{}\n{edges_per_node}\n", sizes.join("x"));
    for range in ranges {
        text.push_str(&format!("{}\n", range.end - range.start));
    }
    let hash = hash::sha256(&[text.as_bytes()]);
    let id: [u8; 8] = hash[..8].try_into().expect("a SHA-256 is 32 bytes");
    u64::from_le_bytes(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_give_ranges_and_the_rest_is_shared_equally() {
        assert_eq!(
            ranges(1001, &[None, None, None]).unwrap(),
            [0..333, 333..667, 667..1001]
        );
        assert_eq!(
            ranges(1001, &[Some(900), Some(100), Some(1)]).unwrap(),
            [0..900, 900..1000, 1000..1001]
        );
        assert_eq!(
            ranges(1001, &[Some(900), None, None]).unwrap(),
            [0..900, 900..950, 950..1001]
        );
        assert_eq!(
            ranges(1001, &[None, Some(1), None]).unwrap(),
            [0..500, 500..501, 501..1001]
        );
        assert_eq!(ranges(1001, &[None]).unwrap(), vec![0..1001]);
        assert_eq!(ranges(3, &[None, None, None]).unwrap(), [0..1, 1..2, 2..3]);
        // No overflow at the largest space.
        let largest = ranges(u64::MAX, &[None; 3]).unwrap();
        assert_eq!(largest.last().unwrap().end, u64::MAX);
        assert_eq!(largest[0].end, u64::MAX / 3);
    }

    #[test]
    fn sizes_no_space_can_hold_are_refused() {
        let refused: [(Vec<Option<u64>>, &[&str]); 8] = [
            (vec![Some(500), Some(500)], &["1000", "1001"]),
            (vec![Some(1001), Some(1)], &["1002", "1001"]),
            (vec![Some(0), None], &["shard 0", "at least 1"]),
            (vec![Some(1000), None, None], &["at least 1"]),
            (vec![Some(1001), None], &["at least 1"]),
            (vec![Some(1002), None], &["1002", "1001"]),
            // Past 2^64: an error, not a panic.
            (vec![Some(u64::MAX), Some(2)], &[]),
            (vec![], &["at least one shard"]),
        ];
        for (sizes, says) in refused {
            let err = ranges(1001, &sizes).unwrap_err().to_string();
            for part in says {
                assert!(err.contains(part), "{sizes:?}: {err}");
            }
        }
    }

    #[test]
    fn the_id_follows_from_the_space_the_edges_and_the_sizes() {
        let space: Dimensions = "7x11x13".parse().unwrap();
        let id = derived_network(space, 3, &[0..900, 900..1001]);
        assert_eq!(id, derived_network(space, 3, &[0..900, 900..1001]));
        assert_ne!(id, derived_network(space, 4, &[0..900, 900..1001]));
        assert_ne!(id, derived_network(space, 3, &[0..901, 901..1001]));
        assert_ne!(
            id,
            derived_network(space, 3, &[0..900, 900..1000, 1000..1001])
        );
        let turned: Dimensions = "11x7x13".parse().unwrap();
        assert_ne!(id, derived_network(turned, 3, &[0..900, 900..1001]));
        // An id is spread over all its bits, not a small number.
        assert!(id > u64::from(u32::MAX), "{id:x}");
    }
}
