//! Tests of `header`.

use super::*;

use crate::domain::format::testing;

#[test]
fn decode_refuses_a_file_length_without_the_targets() {
    let (valid, len) = testing::valid_bytes();
    let shape = Shape::try_new(testing::space(), 3).unwrap();
    let targets: u64 = heads_bytes(shape.nodes);
    assert_eq!(len, shape.fixed_len() + targets);
    // The length of a file of version 7: everything but the section.
    assert_eq!(
        Header::decode(&valid, shape.fixed_len()).unwrap_err(),
        FormatError::LengthMismatch {
            expected: shape.fixed_len() + targets,
            actual: shape.fixed_len(),
        }
    );
}

#[test]
fn decode_refuses_a_targets_length_that_is_not_whole_entries() {
    let (valid, len) = testing::valid_bytes();
    let shape = Shape::try_new(testing::space(), 3).unwrap();
    let heads: u64 = heads_bytes(shape.nodes);
    let entry: u64 = entry_bytes(shape.dimensions);
    for bytes_of_section in [heads - 1, heads + 1, heads + entry - 1, 0, u64::MAX] {
        let mut bytes = valid;
        bytes[52..60].copy_from_slice(&bytes_of_section.to_le_bytes());
        let err = Header::decode(&bytes, len).unwrap_err();
        assert_eq!(
            err,
            FormatError::BadTargets {
                bytes: bytes_of_section
            }
        );
        assert!(err.to_string().contains("synapseTarget"), "{err}");
    }
    // Whole entries are accepted, with the length to match.
    let mut bytes = valid;
    bytes[52..60].copy_from_slice(&(heads + entry).to_le_bytes());
    assert!(Header::decode(&bytes, shape.fixed_len() + heads + entry).is_ok());
}

#[test]
fn decode_rejections() {
    let (valid, len) = testing::valid_bytes();

    let mut bytes = valid;
    bytes[0..8].copy_from_slice(b"NOTSPIKE");
    let err = Header::decode(&bytes, len).unwrap_err();
    assert_eq!(err, FormatError::NotSpikke);
    assert!(err.to_string().contains("not a spikke graph file"));

    let mut bytes = valid;
    bytes[8..12].copy_from_slice(&1u32.to_le_bytes());
    assert_eq!(
        Header::decode(&bytes, len).unwrap_err(),
        FormatError::UnknownVersion(1)
    );
    // A file of version 7 has no section, and is refused by its version.
    let mut bytes = valid;
    bytes[8..12].copy_from_slice(&7u32.to_le_bytes());
    assert_eq!(
        Header::decode(&bytes, len).unwrap_err(),
        FormatError::UnknownVersion(7)
    );
    // A file of version 8 keeps its channels where version 9 keeps its first node.
    let mut bytes = valid;
    bytes[8..12].copy_from_slice(&8u32.to_le_bytes());
    assert_eq!(
        Header::decode(&bytes, len).unwrap_err(),
        FormatError::UnknownVersion(8)
    );

    // The whole network starts at node 0.
    let mut bytes = valid;
    bytes[88..96].copy_from_slice(&1u64.to_le_bytes());
    let err = Header::decode(&bytes, len).unwrap_err();
    assert_eq!(
        err,
        FormatError::BadRange {
            first: 1,
            nodes: 1001
        }
    );
    assert!(err.to_string().contains("truncated or damaged"), "{err}");
    // A first node that leaves no room for the count in a u64.
    let mut bytes = valid;
    bytes[88..96].copy_from_slice(&u64::MAX.to_le_bytes());
    assert_eq!(
        Header::decode(&bytes, len).unwrap_err(),
        FormatError::BadRange {
            first: u64::MAX,
            nodes: 1001
        }
    );

    let mut bytes = valid;
    bytes[12..16].copy_from_slice(&1u32.to_le_bytes());
    let err = Header::decode(&bytes, len).unwrap_err();
    assert_eq!(err, FormatError::Interrupted);
    assert!(
        err.to_string()
            .contains("interrupted while writing this file")
    );

    let mut bytes = valid;
    bytes[12..16].copy_from_slice(&7u32.to_le_bytes());
    assert_eq!(
        Header::decode(&bytes, len).unwrap_err(),
        FormatError::UnknownStatus(7)
    );

    let mut bytes = valid;
    bytes[32..36].copy_from_slice(&12u32.to_le_bytes());
    assert_eq!(
        Header::decode(&bytes, len).unwrap_err(),
        FormatError::BadRecordSizes {
            node: 12,
            edge: 12,
            expected_edge: 12
        }
    );

    // A 3-dimensional space with the edge size of a 5-dimensional one.
    let mut bytes = valid;
    bytes[36..40].copy_from_slice(&16u32.to_le_bytes());
    assert_eq!(
        Header::decode(&bytes, len).unwrap_err(),
        FormatError::BadRecordSizes {
            node: 17,
            edge: 16,
            expected_edge: 12
        }
    );

    let mut bytes = valid;
    bytes[16..24].copy_from_slice(&0u64.to_le_bytes());
    assert_eq!(
        Header::decode(&bytes, len).unwrap_err(),
        FormatError::ZeroCount
    );

    // 7 × 11 × 14 = 1078 nodes, not 1001.
    let mut bytes = valid;
    bytes[112..116].copy_from_slice(&14u32.to_le_bytes());
    let err = Header::decode(&bytes, len).unwrap_err();
    assert_eq!(err, FormatError::BadDimensions { nodes: 1001 });
    assert!(err.to_string().contains("truncated or damaged"), "{err}");

    // A size of 0 is out of range even when nothing else is wrong.
    let mut bytes = valid;
    bytes[116..120].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(
        Header::decode(&bytes, len).unwrap_err(),
        FormatError::BadDimensions { nodes: 1001 }
    );

    // The number of dimensions must be what the sizes say.
    let mut bytes = valid;
    bytes[40..44].copy_from_slice(&4u32.to_le_bytes());
    assert_eq!(
        Header::decode(&bytes, len).unwrap_err(),
        FormatError::BadDimensions { nodes: 1001 }
    );

    let err = Header::decode(&valid, len - 1).unwrap_err();
    assert_eq!(
        err,
        FormatError::LengthMismatch {
            expected: len,
            actual: len - 1
        }
    );
    assert!(err.to_string().contains("truncated or damaged"));
}
