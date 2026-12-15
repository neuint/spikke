//! Tests of `own_replica`: which replica of a network file a machine is.

use super::*;

use std::fs;

use tempfile::TempDir;

use crate::engine::network_file::on_disk;

/// A network file in a folder of its own, with the key files of its replicas beside it: `0a`
/// and `0b` of shard 0 and `1a` of shard 1. `0a` says where it listens, its adapter and its
/// file; `1a` names its key file only when `identity_of_1a`.
fn written(identity_of_1a: bool) -> (TempDir, OnDisk) {
    let dir = tempfile::tempdir().expect("tempdir");
    let key = |name: &str| {
        Identity::create(&dir.path().join(format!("{name}.key")))
            .expect("a key")
            .public_key()
    };
    let last = if identity_of_1a {
        "    identity: 1a.key\n"
    } else {
        ""
    };
    let text = format!(
        "space: 7x11x13\nedges: 3\nshards: 2\nmodel: m.wesl\nsetup: s.wesl\nreplicas:\n  \
         - name: 0a\n    shard: 0\n    address: 127.0.0.1:7001\n    key: {}\n    \
         identity: 0a.key\n    listen: 0.0.0.0:7001\n    adapter: intel\n    file: data/p0.bin\n  \
         - name: 0b\n    shard: 0\n    address: 127.0.0.1:7002\n    key: {}\n    \
         identity: 0b.key\n  \
         - name: 1a\n    shard: 1\n    address: 127.0.0.1:7003\n    key: {}\n{last}",
        key("0a"),
        key("0b"),
        key("1a")
    );
    let path = dir.path().join("net.yaml");
    fs::write(&path, text).expect("write the network file");
    let on_disk = on_disk::read(&path).expect("a network file");
    (dir, on_disk)
}

fn named(name: &str) -> Selection {
    Selection {
        replica: Some(name.to_string()),
        ..Selection::default()
    }
}

fn of_shard(shard: u32) -> Selection {
    Selection {
        shard: Some(shard),
        ..Selection::default()
    }
}

/// What `selection` is refused with.
fn refused(on_disk: &OnDisk, selection: &Selection) -> String {
    match on_disk.own_replica(selection, None, None, &Options::default()) {
        Ok(own) => panic!("found replica {}", own.replica.name),
        Err(error) => error.to_string(),
    }
}

#[test]
fn a_machine_finds_its_replica() {
    let (dir, on_disk) = written(true);
    let found = |selection: &Selection| {
        let own = on_disk.own_replica(selection, None, None, &Options::default());
        let own = own.unwrap_or_else(|error| panic!("{selection:?}: {error}"));
        assert!(
            own.identity.public_key() == own.replica.key,
            "{selection:?}: the key file is the replica's"
        );
        own.replica.name
    };
    // By its key alone, by its name (the key read from its `identity`), by its shard.
    let by_key = Selection {
        identity: Some(dir.path().join("0b.key")),
        ..Selection::default()
    };
    assert_eq!(found(&by_key), "0b");
    assert_eq!(found(&named("0b")), "0b");
    assert_eq!(found(&of_shard(1)), "1a");
    let all = Selection {
        shard: Some(0),
        replica: Some("0a".to_string()),
        identity: Some(dir.path().join("0a.key")),
    };
    assert_eq!(found(&all), "0a");

    // A shard with two replicas, and nothing said at all.
    let several = refused(&on_disk, &of_shard(0));
    assert!(
        several.contains("0a, 0b") && several.contains("--replica"),
        "{several}"
    );
    assert!(several.contains("--identity"), "{several}");
    let nothing = refused(&on_disk, &Selection::default());
    for flag in ["--shard", "--replica", "--identity"] {
        assert!(nothing.contains(flag), "{flag}: {nothing}");
    }
    // What is said disagrees.
    let other_shard = Selection {
        shard: Some(1),
        ..named("0a")
    };
    assert!(refused(&on_disk, &other_shard).contains("shard 0"));
    let other_key = Selection {
        identity: Some(dir.path().join("0a.key")),
        ..named("1a")
    };
    let error = refused(&on_disk, &other_key);
    assert!(error.contains("'0a'") && error.contains("'1a'"), "{error}");
    // A key the file doesn't list.
    let stranger = dir.path().join("stranger.key");
    Identity::create(&stranger).expect("a key");
    let by_stranger = Selection {
        identity: Some(stranger),
        ..Selection::default()
    };
    let error = refused(&on_disk, &by_stranger);
    assert!(error.contains("lists no replica with the key"), "{error}");
    assert!(error.starts_with(&on_disk.path().display().to_string()));
}

#[test]
fn a_replica_needs_the_file_of_its_key() {
    // `1a` names no key file, and the command line gives none.
    let (dir, on_disk) = written(false);
    let error = refused(&on_disk, &named("1a"));
    assert!(
        error.contains("'1a'") && error.contains("identity"),
        "{error}"
    );
    assert!(error.contains("--identity"), "{error}");
    // The file its entry names holds another key.
    let text = fs::read_to_string(on_disk.path()).expect("read");
    let path = dir.path().join("mixed.yaml");
    fs::write(&path, text.replace("identity: 0b.key", "identity: 0a.key")).expect("write");
    let mixed = on_disk::read(&path).expect("a network file");
    let error = refused(&mixed, &named("0b"));
    assert!(
        error.contains("0a.key") && error.contains("'0b'"),
        "{error}"
    );
    // A file that lists no replica has none to be.
    let path = dir.path().join("bare.yaml");
    fs::write(&path, "space: 7x11x13\nedges: 3\n").expect("write");
    let bare = on_disk::read(&path).expect("a network file");
    assert!(refused(&bare, &of_shard(0)).contains("lists no replicas"));
}

#[test]
fn a_flag_wins_over_the_files_setting() {
    let (dir, on_disk) = written(true);
    let own = on_disk
        .own_replica(&named("0a"), None, None, &Options::default())
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(own.listen.as_deref(), Some("0.0.0.0:7001"));
    assert_eq!(own.options.adapter.as_deref(), Some("intel"));
    assert_eq!(own.file, dir.path().join("data/p0.bin"));
    // The model is the file's, and a run applies no set-up file.
    assert_eq!(own.options.model, Some(dir.path().join("m.wesl")));
    assert!(own.options.setups.is_empty());

    let flags = Options {
        adapter: Some("amd".to_string()),
        ..Options::default()
    };
    let given = Path::new("x.bin");
    let own = on_disk
        .own_replica(&named("0a"), Some(given), Some("0.0.0.0:9"), &flags)
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(own.listen.as_deref(), Some("0.0.0.0:9"));
    assert_eq!(own.options.adapter.as_deref(), Some("amd"));
    assert_eq!(own.file, given);

    // A replica that says nothing of itself: the file's name for its shard, its own address.
    let own = on_disk
        .own_replica(&named("0b"), None, None, &Options::default())
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(own.file, dir.path().join("net.0of2.bin"));
    assert_eq!((own.listen, own.options.adapter), (None, None));
}
