//! Tests of `dimensions`.

use super::*;

use crate::domain::format::testing;

#[test]
fn an_edge_stores_a_coordinate_for_each_dimension_in_use() {
    let sizes: [&[u32]; 7] = [
        &[1000],
        &[64, 64],
        &[7, 11, 13],
        &[4, 4, 4, 4],
        &[2, 3, 4, 5, 6],
        // A trailing dimension of size 1 isn't in use, one in the middle is.
        &[64, 64, 1],
        &[64, 1, 16],
    ];
    let expected = [(1, 8), (2, 10), (3, 12), (4, 14), (5, 16), (2, 10), (3, 12)];
    for (sizes, (count, edge_bytes)) in sizes.iter().zip(expected) {
        let dimensions = Dimensions::try_new(sizes).unwrap();
        assert_eq!(dimensions.count(), count, "{sizes:?}");
        assert_eq!(dimensions.edge_to_bytes(), 2 * count, "{sizes:?}");
        assert_eq!(dimensions.edge_bytes(), edge_bytes, "{sizes:?}");
    }
    // A single point is still a space of one dimension.
    assert_eq!(Dimensions::try_new(&[1]).unwrap().edge_bytes(), 8);
}

#[test]
fn dimensions_pad_with_ones_and_validate() {
    let dimensions = testing::space();
    assert_eq!(dimensions.sizes()[..5], [7, 11, 13, 1, 1]);
    assert!(dimensions.sizes()[5..].iter().all(|&size| size == 1));
    assert_eq!(dimensions.node_count(), 1001);
    assert_eq!(
        Dimensions::try_new(&[65_536; 5]).unwrap_err().to_string(),
        "graph too large: a [65536, 65536, 65536, 65536, 65536] space has 2^64 nodes or \
         more (5 dimensions)"
    );
    for bad in [&[][..], &[0], &[65_537], &[2; 64], &[1; 65]] {
        assert!(Dimensions::try_new(bad).is_err(), "{bad:?} should fail");
    }
    // As many dimensions as a space of fewer than 2^64 nodes can have.
    let many = Dimensions::try_new(&[2; 63]).unwrap();
    assert_eq!(many.count(), 63);
    assert_eq!(many.node_count(), 1 << 63);
    assert_eq!(many.edge_bytes(), 6 + 2 * 63);
    let seven = Dimensions::try_new(&[3, 4, 5, 2, 2, 3, 2]).unwrap();
    assert_eq!(seven.count(), 7);
    assert_eq!(seven.edge_bytes(), 20);
    let last = seven.node_count() - 1;
    assert_eq!(seven.position(last)[..7], [2, 3, 4, 1, 1, 2, 1]);
    assert_eq!(seven.index_of(&seven.position(last)), Some(last));
}

#[test]
fn dimensions_parse_and_display() {
    let parsed: Dimensions = "7x11x13".parse().unwrap();
    assert_eq!(parsed, testing::space());
    assert_eq!(parsed.to_string(), "7x11x13");
    let parsed: Dimensions = "1001".parse().unwrap();
    assert_eq!(parsed.sizes()[..5], [1001, 1, 1, 1, 1]);
    assert_eq!(parsed.to_string(), "1001");
    let parsed: Dimensions = "1x1x1x1x1".parse().unwrap();
    assert_eq!(parsed.to_string(), "1");
    // Inner dimensions of size 1 are kept.
    let parsed: Dimensions = "2x1x3".parse().unwrap();
    assert_eq!(parsed.to_string(), "2x1x3");
    for bad in ["", "x", "4x", "4xx4", "4*4", "-1", "1.5", "0x4", "70000"] {
        assert!(bad.parse::<Dimensions>().is_err(), "{bad:?} should fail");
    }
}

#[test]
fn position_is_mixed_radix_with_dimension_0_first() {
    let dimensions = testing::space();
    assert_eq!(dimensions.position(0)[..5], [0, 0, 0, 0, 0]);
    assert_eq!(dimensions.position(1)[..5], [1, 0, 0, 0, 0]);
    assert_eq!(dimensions.position(7)[..5], [0, 1, 0, 0, 0]);
    assert_eq!(dimensions.position(77)[..5], [0, 0, 1, 0, 0]);
    // 1000 = 6 + 7 * (10 + 11 * 12)
    assert_eq!(dimensions.position(1000)[..5], [6, 10, 12, 0, 0]);
}

#[test]
fn index_of_is_the_inverse_of_position() {
    let dimensions = testing::space();
    for index in [0u64, 1, 6, 7, 76, 77, 500, 1000] {
        let position = dimensions.position(index);
        assert_eq!(dimensions.index_of(&position), Some(index));
    }
    assert_eq!(dimensions.index_of(&[7, 0, 0, 0, 0]), None);
    assert_eq!(dimensions.index_of(&[0, 0, 0, 1, 0]), None);
    // The largest space: the last node's index doesn't overflow.
    let huge = Dimensions::try_new(&[65_536, 65_536, 65_536, 65_535]).unwrap();
    let last = huge.node_count() - 1;
    assert_eq!(huge.index_of(&huge.position(last)), Some(last));
}

#[test]
fn positions_round_trip_through_bytes() {
    let position = [0, 1, 255, 256, 65_535];
    let mut bytes = [0u8; 10];
    encode_position(&position, &mut bytes);
    assert_eq!(bytes, [0, 0, 1, 0, 255, 0, 0, 1, 255, 255]);
    assert_eq!(decode_position(&bytes)[..5], position);

    // A space of 2 dimensions stores 2 coordinates.
    let mut bytes = [0u8; 4];
    encode_position(&[300, 7, 0, 0, 0], &mut bytes);
    assert_eq!(bytes, [44, 1, 7, 0]);
    assert_eq!(decode_position(&bytes)[..5], [300, 7, 0, 0, 0]);
}
