//! Tests of `header`.

use super::*;

use crate::domain::format::testing;

#[test]
fn encode_lays_out_fields_little_endian() {
    let header = Header {
        shape: Shape::try_new(testing::space(), 3).unwrap(),
        status: Status::Complete,
        tick: 0,
        targets: heads_bytes(1001),
    };
    let bytes = header.encode();
    assert_eq!(&bytes[0..8], b"SPIKKEGR");
    assert_eq!(&bytes[8..12], &9u32.to_le_bytes());
    assert_eq!(&bytes[12..16], &0u32.to_le_bytes());
    assert_eq!(&bytes[16..24], &1001u64.to_le_bytes());
    assert_eq!(&bytes[24..32], &3u64.to_le_bytes());
    assert_eq!(&bytes[32..36], &17u32.to_le_bytes());
    assert_eq!(&bytes[36..40], &12u32.to_le_bytes());
    // The space uses 3 dimensions; the header holds the size of every one it has room for.
    assert_eq!(&bytes[40..44], &3u32.to_le_bytes());
    assert_eq!(&bytes[44..52], &[0u8; 8], "no set-up");
    assert_eq!(
        &bytes[52..60],
        &8_016u64.to_le_bytes(),
        "synapseTarget length"
    );
    assert_eq!(bytes.len(), 360);
    assert!(
        bytes[104 + 4 * 3..]
            .chunks_exact(4)
            .all(|size| size == 1u32.to_le_bytes())
    );
    for (k, size) in [7u32, 11, 13, 1, 1].iter().enumerate() {
        assert_eq!(
            &bytes[104 + 4 * k..108 + 4 * k],
            &size.to_le_bytes(),
            "dimension {k}"
        );
    }
    assert_eq!(&bytes[60..64], &0u32.to_le_bytes(), "shard index");
    assert_eq!(&bytes[64..68], &1u32.to_le_bytes(), "shard count");
    assert_eq!(&bytes[68..72], &1u32.to_le_bytes(), "channels");
    assert!(bytes[72..88].iter().all(|&b| b == 0));
    assert_eq!(&bytes[88..96], &0u64.to_le_bytes(), "first node");
    assert!(bytes[96..104].iter().all(|&b| b == 0));

    let header = Header {
        shape: header
            .shape
            .with_model(3, 0x0123_4567_89ab_cdef)
            .unwrap()
            .with_setup(0x1122_3344_5566_7788),
        status: Status::Complete,
        tick: 0x1_0000_0002,
        targets: heads_bytes(1001),
    };
    let bytes = header.encode();
    assert_eq!(&bytes[80..88], &0x1_0000_0002u64.to_le_bytes(), "tick");
    assert_eq!(&bytes[68..72], &3u32.to_le_bytes(), "channels");
    assert_eq!(
        &bytes[44..52],
        &0x1122_3344_5566_7788u64.to_le_bytes(),
        "set-up"
    );
    assert_eq!(&bytes[88..96], &[0; 8], "first node");
    assert_eq!(
        &bytes[96..104],
        &0x0123_4567_89ab_cdefu64.to_le_bytes(),
        "model"
    );
}

#[test]
fn header_round_trips_the_targets_length() {
    let shape = Shape::try_new(testing::space(), 3).unwrap();
    // The heads and three entries.
    let targets: u64 = heads_bytes(shape.nodes) + 3 * entry_bytes(shape.dimensions);
    let header = Header {
        shape,
        status: Status::Complete,
        tick: 4,
        targets,
    };
    let bytes = header.encode();
    assert_eq!(&bytes[52..60], &targets.to_le_bytes());
    assert_eq!(header.file_len(), shape.fixed_len() + targets);
    assert_eq!(shape.target_section_offset(), shape.fixed_len());
    assert_eq!(Header::decode(&bytes, header.file_len()).unwrap(), header);
}

#[test]
fn decode_round_trips() {
    let shape = Shape::try_new(testing::space(), 3).unwrap();
    let header = Header {
        shape,
        status: Status::Complete,
        tick: 0,
        targets: heads_bytes(shape.nodes),
    };
    let decoded = Header::decode(&header.encode(), header.file_len()).unwrap();
    assert_eq!(decoded, header);

    // A model's channels make the file longer, and the tick count comes back.
    let shape = shape.with_model(4, 99).unwrap();
    let header = Header {
        shape,
        status: Status::Complete,
        tick: 12_345,
        targets: heads_bytes(shape.nodes),
    };
    let decoded = Header::decode(&header.encode(), header.file_len()).unwrap();
    assert_eq!(decoded, header);
    let mut bad = header.encode();
    bad[68..72].copy_from_slice(&17u32.to_le_bytes());
    assert_eq!(
        Header::decode(&bad, header.file_len()).unwrap_err(),
        FormatError::BadChannels(17)
    );
}

#[test]
fn a_shard_header_round_trips_and_is_checked() {
    let shard = Shard::try_new(1, 3).unwrap();
    let shape = Shape::try_new_shard(testing::space(), 3, shard, 0xfeed_beef).unwrap();
    assert_eq!((shape.first_node, shape.nodes), (333, 334));
    assert_eq!(shape.fixed_len(), 360 + 334 * 17 + 334 * 3 * 12 + 334 * 4);
    let header = Header {
        shape,
        status: Status::Complete,
        tick: 0,
        targets: heads_bytes(shape.nodes),
    };
    let bytes = header.encode();
    assert_eq!(&bytes[16..24], &334u64.to_le_bytes());
    assert_eq!(&bytes[72..80], &0xfeed_beefu64.to_le_bytes());
    assert_eq!(&bytes[88..96], &333u64.to_le_bytes(), "first node");
    assert_eq!(Header::decode(&bytes, header.file_len()).unwrap(), header);

    let mut bad = bytes;
    bad[60..64].copy_from_slice(&3u32.to_le_bytes());
    let err = Header::decode(&bad, header.file_len()).unwrap_err();
    assert_eq!(err, FormatError::BadShard { index: 3, count: 3 });
    assert!(err.to_string().contains("shard 3 of 3"), "{err}");

    // Shard 0 of 3 starts the space, and this file starts at node 333.
    let mut bad = bytes;
    bad[60..64].copy_from_slice(&0u32.to_le_bytes());
    let err = Header::decode(&bad, header.file_len()).unwrap_err();
    assert_eq!(
        err,
        FormatError::BadRange {
            first: 333,
            nodes: 334
        }
    );
    assert!(err.to_string().contains("334 nodes from node 333"), "{err}");

    // More shards than nodes would leave some empty.
    let tiny = Dimensions::try_new(&[2]).unwrap();
    let err = Shape::try_new_shard(tiny, 1, Shard::try_new(0, 3).unwrap(), 0).unwrap_err();
    assert!(err.to_string().contains("would be empty"), "{err}");
    // And a shard that isn't empty itself is refused when one before it would be.
    assert!(Shape::try_new_shard(tiny, 1, Shard::try_new(1, 3).unwrap(), 0).is_err());
}

#[test]
fn a_header_keeps_the_first_node_of_an_uneven_shard() {
    let shard = Shard::try_new(1, 3).unwrap();
    let shape = Shape::try_new_part(testing::space(), 3, shard, 900..1000, 7).unwrap();
    assert_eq!((shape.first_node, shape.nodes), (900, 100));
    let header = Header {
        shape,
        status: Status::Complete,
        tick: 0,
        targets: heads_bytes(100),
    };
    let bytes = header.encode();
    assert_eq!(bytes[16..24], 100u64.to_le_bytes(), "node count");
    assert_eq!(bytes[88..96], 900u64.to_le_bytes(), "first node");
    assert_eq!(bytes[68..72], 1u32.to_le_bytes(), "channels");
    assert_eq!(bytes[8..12], 9u32.to_le_bytes(), "version");
    assert_eq!(Header::decode(&bytes, header.file_len()), Ok(header));

    // A range its shard can't hold is refused when the shape is made.
    for range in [0..100, 900..1001, 900..900, 1000..1002] {
        let err = Shape::try_new_part(testing::space(), 3, shard, range.clone(), 7).unwrap_err();
        assert!(err.to_string().contains("shard 1/3"), "{range:?}: {err}");
    }
}

#[test]
fn writing_status_encodes_as_one() {
    let header = Header {
        shape: Shape::try_new(Dimensions::try_new(&[2]).unwrap(), 2).unwrap(),
        status: Status::Writing,
        tick: 0,
        targets: heads_bytes(2),
    };
    assert_eq!(&header.encode()[12..16], &1u32.to_le_bytes());
}
