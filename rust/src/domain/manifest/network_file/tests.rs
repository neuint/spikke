//! Tests of `network_file`: what a file reads as, and what replicas must agree on.

use super::*;

use std::time::Duration;

use crate::domain::manifest::testing;

fn parse(text: &str) -> Manifest {
    NetworkFile::parse(text).expect("a network file").manifest
}

/// The example of `testing` with `more` after it.
fn with(more: &str) -> String {
    format!("{}{more}\n", testing::text())
}

#[test]
fn reads_the_network_the_shards_and_the_run() {
    let manifest = testing::manifest();
    assert_eq!(manifest.network, 0xabc);
    assert_eq!(manifest.checkpoint, 100);
    let rule = manifest.rule(0);
    assert_eq!((rule.quorum, rule.size, rule.retries), (2, 3, 2));
    assert_eq!((manifest.log, manifest.from), (4, 0));
    assert_eq!(manifest.shards(), 2);
    assert_eq!((manifest.quorum(0), manifest.quorum(1)), (2, 1));
    let names: Vec<&str> = manifest.replicas.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["0a", "0b", "0c", "1a"]);
    assert_eq!(manifest.group(0).count(), 3);
    let own = manifest
        .replica_with(&testing::key(2).parse().unwrap())
        .expect("0b");
    assert_eq!((own.name.as_str(), own.shard), ("0b", 0));
    assert!(
        manifest
            .replica_with(&testing::key(9).parse().unwrap())
            .is_none()
    );
    assert_eq!(manifest.peers_of("0b").len(), 3);
    assert_eq!(manifest.replica_named("1a").map(|r| r.shard), Some(1));
    // The network itself: its space, its edges, and the nodes of every shard.
    assert_eq!(manifest.dimensions, "7x11x13".parse().unwrap());
    assert_eq!(manifest.edges_per_node, 3);
    assert_eq!(manifest.ranges(), [0..500, 500..1001]);
    let shape = manifest.shape(1).unwrap();
    assert_eq!(
        (shape.first_node, shape.nodes, shape.network),
        (500, 501, 0xabc)
    );
    let shard = shape.shard;
    assert_eq!(
        (shard.index(), shard.count(), shape.edges_per_node),
        (1, 2, 3)
    );
    assert!(manifest.shape(2).is_err());
}

#[test]
fn the_settings_of_a_run_have_defaults_and_bounds() {
    let plain = parse("space: 7x11x13\nedges: 3\n");
    assert_eq!(
        (plain.checkpoint, plain.retries, plain.log, plain.from),
        (0, 0, 4, 0)
    );
    let longer = parse(&with("log: 50"));
    assert_eq!(longer.log, 50);
    assert_ne!(longer.hash(), testing::manifest().hash());
    assert_eq!(parse(&with("log: 1048576")).log, 1 << 20);
    let later = parse(&with("from: 70"));
    assert_eq!(later.from, 70);
    assert_ne!(later.hash(), testing::manifest().hash());
    let most = testing::text().replace("retries: 2", "retries: 8");
    assert_eq!(parse(&most).retries, 8);
    let too_many = testing::text().replace("retries: 2", "retries: 9");
    assert!(NetworkFile::parse(&too_many).is_err());
}

#[test]
fn a_file_without_an_id_or_replicas_is_a_network_to_create() {
    let text = "space: 7x11x13\nedges: 3\nshards:\n  - nodes: 900\n  -\n  - {}\n";
    let manifest = parse(text);
    assert_eq!(manifest.ranges(), [0..900, 900..950, 950..1001]);
    assert!(manifest.replicas.is_empty());
    assert_eq!(
        (manifest.quorum(0), manifest.quorum(2), manifest.shards()),
        (1, 1, 3)
    );
    // The id follows from the file: the same again, another for other sizes.
    assert_eq!(manifest.network, parse(text).network);
    assert_ne!(manifest.network, parse(&text.replace("900", "899")).network);
    assert_eq!(manifest.shape(2).unwrap().network, manifest.network);
    // One shard unless the file says more, and a count is the equal split.
    let whole = parse("space: 7x11x13\nedges: 3\n");
    assert_eq!(whole.ranges(), vec![0..1001]);
    assert_eq!(
        parse("space: 7x11x13\nedges: 3\nshards: 3\n").ranges(),
        [0..333, 333..667, 667..1001]
    );
}

#[test]
fn the_key_decides_what_a_value_is() {
    let id = |written: &str| parse(&format!("network: {written}\nspace: 4x4\nedges: 1\n")).network;
    assert_eq!(id("1e5"), 0x1e5);
    assert_eq!(id("0010"), 0x10);
    assert_eq!(id("\"5f3a\""), 0x5f3a);
    assert_eq!(id("ABCDEF0123456789"), 0xabcd_ef01_2345_6789);
    let named = format!(
        "space: 4x4\nedges: 1\nreplicas:\n{}",
        testing::replica("01", 0, 7001, 1)
    );
    assert_eq!(parse(&named).replicas[0].name, "01");
}

#[test]
fn the_hash_covers_what_replicas_must_agree_on() {
    let hash = |text: &str| parse(text).hash();
    let base = testing::text();
    let changes = [
        ("network: abc", "network: abd"),
        ("space: 7x11x13", "space: 11x7x13"),
        ("edges: 3", "edges: 4"),
        (
            "shards: [{}, {quorum: 1}]",
            "shards: [{nodes: 501}, {quorum: 1}]",
        ),
        ("quorum: 2", "quorum: 3"),
        ("checkpoint: 100", "checkpoint: 101"),
        ("retries: 2", "retries: 1"),
        ("name: 1a", "name: 1z"),
        ("127.0.0.1:7003", "127.0.0.1:7005"),
    ];
    for (old, new) in changes {
        assert!(base.contains(old), "{old}");
        assert_ne!(hash(&base.replace(old, new)), hash(&base), "{old} -> {new}");
    }
    assert_ne!(
        hash(&base.replace(&testing::key(3), &testing::key(5))),
        hash(&base)
    );
    assert_ne!(hash(&with("log: 50")), hash(&base));
    assert_ne!(hash(&with("from: 70")), hash(&base));
    // The shard of a replica, with both shards keeping one.
    let of_shard = |shard: u32| hash(&format!("{base}{}", testing::replica("x", shard, 7009, 9)));
    assert_ne!(of_shard(0), of_shard(1));

    // The writing doesn't count: comments, the order of keys and of replicas, quotes.
    let rewritten = format!(
        "replicas:\n{}{}{}{}retries: '2'\ncheckpoint: \"100\" # ticks\nquorum: 2\n\
         shards:\n  - {{}}\n  - quorum: 1\nedges: 3\nspace: 7x11x13\nnetwork: 0abc\n",
        testing::replica("0a", 0, 7001, 1),
        testing::replica("0c", 0, 7004, 4),
        testing::replica("0b", 0, 7002, 2),
        testing::replica("1a", 1, 7003, 3)
    );
    assert_eq!(hash(&rewritten), hash(&base));
    // Nor does how the sizes are given: a count, empty entries, or the same numbers written.
    let sized = |shards: &str| hash(&format!("space: 7x11x13\nedges: 3\nshards: {shards}\n"));
    assert_eq!(sized("3"), sized("[{}, {}, {}]"));
    assert_eq!(
        sized("3"),
        sized("[{nodes: 333}, {nodes: 334}, {nodes: 334}]")
    );
    assert_ne!(sized("3"), sized("[{nodes: 334}, {}, {}]"));
}

#[test]
fn a_file_says_what_each_machine_runs_with() {
    let replicas = format!(
        "replicas:\n{}    file: data/p0.bin\n    adapter: intel\n    ram-budget: 48G\n    \
         gpu-budget: 512M\n    identity: keys/0a.key\n    listen: 0.0.0.0:7001\n{}",
        testing::replica("0a", 0, 7001, 1),
        testing::replica("0b", 0, 7002, 2)
    );
    let text = format!(
        "space: 7x11x13\nedges: 3\nmodel: models/ring.wesl\nsetup: [a.wesl, b.wesl]\n{replicas}"
    );
    let file = NetworkFile::parse(&text).expect("a network file");
    assert_eq!(file.model.as_deref(), Some("models/ring.wesl"));
    assert_eq!(file.setups, ["a.wesl", "b.wesl"]);
    let own = file.own("0a").expect("0a");
    assert_eq!(own.file.as_deref(), Some("data/p0.bin"));
    assert_eq!(own.adapter.as_deref(), Some("intel"));
    assert_eq!(own.ram_budget, Some(51_539_607_552));
    assert_eq!(own.gpu_budget, Some(512 << 20));
    assert_eq!(own.identity.as_deref(), Some("keys/0a.key"));
    assert_eq!(own.listen.as_deref(), Some("0.0.0.0:7001"));
    assert_eq!(file.own("0b"), Some(&Own::default()));
    assert!(file.own("9z").is_none());
    // One set-up file needs no list, and a file may name neither.
    let one = NetworkFile::parse("space: 4x4\nedges: 1\nsetup: s.wesl\n").expect("a file");
    assert_eq!((one.model, one.setups), (None, vec!["s.wesl".to_string()]));
    let none = NetworkFile::parse("space: 4x4\nedges: 1\n").expect("a file");
    assert_eq!((none.model, none.setups), (None, Vec::new()));
    // What a machine runs with is its own: replicas agree on the same hash without it.
    let plain = format!(
        "space: 7x11x13\nedges: 3\nreplicas:\n{}{}",
        testing::replica("0a", 0, 7001, 1),
        testing::replica("0b", 0, 7002, 2)
    );
    assert_eq!(file.manifest.hash(), parse(&plain).hash());
}

#[test]
fn a_file_says_how_long_a_run_waits_before_every_tick() {
    let file = |text: &str| NetworkFile::parse(text).expect("a network file");
    assert_eq!(file("space: 4x4\nedges: 1\n").delay, None);
    assert_eq!(
        file("space: 4x4\nedges: 1\ndelay: 250\n").delay,
        Some(Duration::from_millis(250))
    );
    assert_eq!(
        file("space: 4x4\nedges: 1\ndelay: 0\n").delay,
        Some(Duration::ZERO)
    );
    // Beside replicas too, and it is no part of what they must agree on.
    let paced = file(&with("delay: 250"));
    assert_eq!(paced.delay, Some(Duration::from_millis(250)));
    assert_eq!(paced.manifest.hash(), testing::manifest().hash());
}
