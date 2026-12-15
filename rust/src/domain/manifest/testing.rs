//! What the tests of this folder share.

use crate::domain::manifest::members::Manifest;
use crate::domain::manifest::network_file::NetworkFile;

pub(super) fn key(byte: u8) -> String {
    format!("ed25519:{}", format!("{byte:02x}").repeat(32))
}

/// The lines of one replica of a `replicas` list, listening on `127.0.0.1:port`.
pub(super) fn replica(name: &str, shard: u32, port: u16, key_byte: u8) -> String {
    format!(
        "  - name: {name}\n    shard: {shard}\n    address: 127.0.0.1:{port}\n    key: {}\n",
        key(key_byte)
    )
}

/// A network file: a 7 × 11 × 13 space in two shards, three replicas of shard 0 and one of
/// shard 1. It ends with its replicas, so a test adds a replica or a setting after it.
pub(super) fn text() -> String {
    format!(
        "# two shards\nnetwork: abc\nspace: 7x11x13\nedges: 3\nshards: [{{}}, {{quorum: 1}}]\n\
         quorum: 2\ncheckpoint: 100\nretries: 2\nreplicas:\n{}{}{}{}",
        replica("1a", 1, 7003, 3),
        replica("0b", 0, 7002, 2),
        replica("0a", 0, 7001, 1),
        replica("0c", 0, 7004, 4)
    )
}

/// What [`text`] reads as.
pub(super) fn manifest() -> Manifest {
    NetworkFile::parse(&text())
        .expect("a network file")
        .manifest
}
