//! A shard: which part of a network a file holds, and the nodes it may hold.

use std::error::Error;
use std::fmt;
use std::ops::Range;
use std::str::FromStr;

use crate::platform::error;

/// Which part of a network a file holds: shard `index` of `count` parts, each a run of
/// consecutive nodes. Which nodes it holds the file's `Shape` says: the parts are equal
/// ([`Shard::nodes`]) unless a network file gave them sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shard {
    index: u32,
    count: u32,
}

impl Shard {
    /// The whole network in one file: shard 0 of 1.
    pub const WHOLE: Shard = Shard { index: 0, count: 1 };

    /// Shard `index` of `count`; `index` must be below `count`.
    pub fn try_new(index: u32, count: u32) -> error::Result<Shard> {
        if index >= count {
            return Err(format!(
                "shard {index} of {count}: shards are numbered from 0, so the last of {count} is \
                 {}",
                count.saturating_sub(1)
            )
            .into());
        }
        Ok(Shard { index, count })
    }

    /// This shard's number, from 0.
    #[must_use]
    pub fn index(&self) -> u32 {
        self.index
    }

    /// How many shards the network is split into.
    #[must_use]
    pub fn count(&self) -> u32 {
        self.count
    }

    /// The nodes this shard holds in the equal split of the `total` nodes of the space. The
    /// shards of a network cover the space without gaps or overlap, and those of the equal split
    /// differ in size by at most one node.
    #[must_use]
    pub fn nodes(&self, total: u64) -> Range<u64> {
        let boundary = |k: u32| -> u64 {
            let nodes = u128::from(total) * u128::from(k) / u128::from(self.count);
            u64::try_from(nodes).expect("at most `total`, which fits in u64")
        };
        boundary(self.index)..boundary(self.index + 1)
    }

    /// Whether this shard can hold `nodes` of a space of `total`: at least one node, within the
    /// space, with a node left for every shard before it and after it, the first shard from
    /// node 0 and the last to the end of the space.
    #[must_use]
    pub fn fits(&self, nodes: &Range<u64>, total: u64) -> bool {
        let before = u64::from(self.index);
        let after = u64::from(self.count - 1 - self.index);
        nodes.start < nodes.end
            && nodes.end <= total
            && nodes.start >= before
            && total - nodes.end >= after
            && (before == 0) == (nodes.start == 0)
            && (after == 0) == (nodes.end == total)
    }
}

/// Where `parts`, the nodes of the files of a network in shard order, stop covering a space of
/// `total` nodes without gaps or overlap: the index of the first part that doesn't start where
/// the one before it ends (node 0 for the first), `parts.len()` when only the end of the space
/// is missed, and `None` when they cover it.
#[must_use]
pub fn tiling_break(parts: &[Range<u64>], total: u64) -> Option<usize> {
    let mut next: u64 = 0;
    for (index, part) in parts.iter().enumerate() {
        if part.start != next {
            return Some(index);
        }
        next = part.end;
    }
    (next != total).then_some(parts.len())
}

/// Parses `K/N`: shard `K` of `N`, numbered from 0.
impl FromStr for Shard {
    type Err = Box<dyn Error>;

    fn from_str(text: &str) -> error::Result<Shard> {
        let parts: Option<(u32, u32)> = text
            .split_once('/')
            .and_then(|(index, count)| Some((index.parse().ok()?, count.parse().ok()?)));
        let Some((index, count)) = parts else {
            return Err(format!(
                "a shard is K/N, part K of N numbered from 0, like 0/2 and 1/2, got '{text}'"
            )
            .into());
        };
        Shard::try_new(index, count)
    }
}

/// Formats as `K/N`.
impl fmt::Display for Shard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.index, self.count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shards_cover_the_space_without_gaps() {
        // 1001 nodes in 3 shards: 333, 334 and 334 nodes.
        let ranges: Vec<Range<u64>> = (0..3)
            .map(|k| Shard::try_new(k, 3).unwrap().nodes(1001))
            .collect();
        assert_eq!(ranges, [0..333, 333..667, 667..1001]);
        assert_eq!(Shard::WHOLE.nodes(1001), 0..1001);
        // No overflow at the largest space.
        let last = Shard::try_new(u32::MAX - 1, u32::MAX).unwrap();
        assert_eq!(last.nodes(u64::MAX).end, u64::MAX);
    }

    #[test]
    fn a_shard_fits_any_range_that_leaves_room_for_the_others() {
        let shard = |k: u32| Shard::try_new(k, 3).unwrap();
        assert!(shard(0).fits(&(0..900), 1001));
        assert!(shard(1).fits(&(900..1000), 1001));
        assert!(shard(2).fits(&(1000..1001), 1001));
        assert!(
            !shard(0).fits(&(1..900), 1001),
            "the first shard starts the space"
        );
        assert!(
            !shard(2).fits(&(900..1000), 1001),
            "the last shard ends the space"
        );
        assert!(!shard(1).fits(&(900..900), 1001), "empty");
        assert!(
            !shard(1).fits(&(0..10), 1001),
            "shard 0 needs a node before it"
        );
        assert!(
            !shard(1).fits(&(5..1001), 1001),
            "shard 2 needs a node after it"
        );
        assert!(!shard(1).fits(&(5..1002), 1001), "past the space");
        assert!(Shard::WHOLE.fits(&(0..1001), 1001));
        assert!(!Shard::WHOLE.fits(&(0..1000), 1001));
        // Every shard of the equal split fits its own range.
        for k in 0..3 {
            assert!(shard(k).fits(&shard(k).nodes(1001), 1001), "shard {k}");
        }
    }

    #[test]
    fn parts_tile_the_space_or_say_where_they_break() {
        assert_eq!(tiling_break(&[0..900, 900..1000, 1000..1001], 1001), None);
        assert_eq!(tiling_break(&[Shard::WHOLE.nodes(1001)], 1001), None);
        assert_eq!(tiling_break(&[1..900, 900..1001], 1001), Some(0));
        assert_eq!(tiling_break(&[0..333, 900..1001], 1001), Some(1), "a gap");
        assert_eq!(
            tiling_break(&[0..500, 400..1001], 1001),
            Some(1),
            "an overlap"
        );
        assert_eq!(
            tiling_break(&[0..500, 500..1000], 1001),
            Some(2),
            "short of the end"
        );
    }

    #[test]
    fn shards_parse_and_display() {
        let shard: Shard = "1/3".parse().unwrap();
        assert_eq!((shard.index(), shard.count()), (1, 3));
        assert_eq!(shard.to_string(), "1/3");
        for bad in ["", "1", "3/3", "0/0", "-1/2", "a/b", "1/2/3"] {
            assert!(bad.parse::<Shard>().is_err(), "{bad:?} should fail");
        }
    }
}
