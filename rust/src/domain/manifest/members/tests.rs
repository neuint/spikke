//! Tests of `members`: finding a replica by what a machine says of itself.

use super::*;

use crate::domain::manifest::testing;

#[test]
fn a_replica_is_found_by_its_key_its_name_or_its_shard() {
    // 0a, 0b and 0c of shard 0, and 1a of shard 1.
    let manifest = testing::manifest();
    let key: PublicKey = testing::key(2).parse().unwrap();
    let name = |found: error::Result<Option<&Replica>>| {
        found
            .expect("no refusal")
            .map(|replica| replica.name.clone())
    };
    let found = |name: &str| Some(name.to_string());
    assert_eq!(
        name(manifest.find_replica(Some(&key), None, None)),
        found("0b")
    );
    assert_eq!(
        name(manifest.find_replica(None, Some("0c"), None)),
        found("0c")
    );
    assert_eq!(
        name(manifest.find_replica(None, None, Some(1))),
        found("1a")
    );
    assert_eq!(
        name(manifest.find_replica(Some(&key), Some("0b"), Some(0))),
        found("0b")
    );
    // Nothing given, and a shard with three replicas: none is picked.
    assert_eq!(name(manifest.find_replica(None, None, None)), None);
    assert_eq!(name(manifest.find_replica(None, None, Some(0))), None);

    let refused = |key: Option<&PublicKey>, name: Option<&str>, shard: Option<u32>| {
        manifest
            .find_replica(key, name, shard)
            .expect_err("a refusal")
            .to_string()
    };
    assert!(refused(None, Some("9z"), None).contains("'9z'"));
    assert!(refused(None, None, Some(9)).contains("shard 9"));
    let other_shard = refused(None, Some("0a"), Some(1));
    assert!(
        other_shard.contains("'0a'") && other_shard.contains("shard 0"),
        "{other_shard}"
    );
    let other_name = refused(Some(&key), Some("0a"), None);
    assert!(
        other_name.contains("'0b'") && other_name.contains("'0a'"),
        "{other_name}"
    );
    let stranger: PublicKey = testing::key(9).parse().unwrap();
    assert!(refused(Some(&stranger), None, None).contains("key"));
}
