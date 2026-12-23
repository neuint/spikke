//! Tests of `network_file`: every file that is refused, with the line the error names.

use super::*;

use crate::domain::manifest::testing;

fn error(text: &str) -> String {
    match NetworkFile::parse(text) {
        Ok(_) => panic!("read without an error:\n{text}"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn a_setting_that_is_wrong_names_its_line() {
    // A two-shard network on lines 1 to 3, and the setting on line 4.
    let refused = [
        ("node: 5", "'node' is not a key"),
        ("network: 0x1f", "hex"),
        ("network: 11112222333344445", "hex"),
        ("network: +1f", "hex"),
        ("network:", "hex"),
        ("retries: 9", "retries"),
        ("retries: -1", "retries"),
        ("log: 0", "log"),
        ("log: 1048577", "log"),
        ("from: 0", "from"),
        ("quorum: 0", "quorum"),
        ("checkpoint: often", "checkpoint"),
        ("delay: soon", "delay"),
        ("delay: -1", "delay"),
        ("delay: 1.5", "delay"),
        ("quorum: [1]", "one value"),
        ("replicas: 3", "a list"),
        ("replicas: [3]", "a replica"),
    ];
    for (setting, says) in refused {
        let err = error(&format!("space: 7x11x13\nedges: 3\nshards: 2\n{setting}\n"));
        assert!(
            err.contains("line 4") && err.contains(says),
            "{setting}: {err}"
        );
    }
}

#[test]
fn a_network_no_space_can_hold_names_its_line() {
    let start = "space: 7x11x13\nedges: 3\n";
    let refused: [(String, &str, &[&str]); 15] = [
        (
            "space: 7x11x13\nedges: 0\n".to_string(),
            "line 2",
            &["edges"],
        ),
        (
            "space: 7x11x13\nedges: three\n".to_string(),
            "line 2",
            &["edges"],
        ),
        ("space: 7x0x13\nedges: 3\n".to_string(), "line 1", &[]),
        (
            "space: [7, 11]\nedges: 3\n".to_string(),
            "line 1",
            &["one value"],
        ),
        (format!("{start}shards: 0\n"), "line 3", &["shards"]),
        (format!("{start}shards: 70000\n"), "line 3", &["shards"]),
        (format!("{start}shards: 1002\n"), "line 3", &["at least 1"]),
        (format!("{start}shards: {{}}\n"), "line 3", &["shards"]),
        (
            format!("{start}shards: []\n"),
            "line 3",
            &["at least one shard"],
        ),
        (
            format!("{start}shards:\n  - nodes: 0\n"),
            "line 4",
            &["nodes"],
        ),
        (
            format!("{start}shards:\n  - nodes: 99999999999999999999999999\n"),
            "line 4",
            &["nodes"],
        ),
        (
            format!("{start}shards:\n  - nodes: 600\n  - nodes: 300\n"),
            "line 3",
            &["900", "1001"],
        ),
        (
            format!("{start}shards:\n  - nodes: 18446744073709551615\n  - nodes: 2\n"),
            "line 3",
            &["1001"],
        ),
        (
            format!("{start}shards:\n  - nodes: 600\n  - size: 300\n"),
            "line 5",
            &["'size' is not a key"],
        ),
        (format!("{start}shards:\n  - 600\n"), "line 4", &["a shard"]),
    ];
    for (text, line, says) in refused {
        let err = error(&text);
        assert!(err.contains(line), "{text}: {err}");
        for part in says {
            assert!(err.contains(part), "{text}: {err}");
        }
    }
    // A file that says nothing, or not what a network is.
    assert!(error("").contains("space"));
    assert!(error("# only a comment\n").contains("space"));
    assert!(error("space: 7x11x13\n").contains("edges"));
    let listed = error("- a\n- b\n");
    assert!(
        listed.contains("line 1") && listed.contains("keys"),
        "{listed}"
    );
    // A network whose edges have no 64-bit index is refused as a shape is.
    let huge = error("space: 65536x65536x65536x65535\nedges: 2\n");
    assert!(huge.contains("too large"), "{huge}");
}

#[test]
fn replicas_that_cannot_run_are_refused() {
    // One shard and its replica 'a' on lines 4 to 7; what a test adds starts on line 8.
    let one = format!(
        "space: 7x11x13\nedges: 3\nreplicas:\n{}",
        testing::replica("a", 0, 1, 1)
    );
    assert!(error(&format!("{one}quorum: 2\n")).contains("can never be met"));
    let own = format!("{one}shards: [{{quorum: 2}}]\n");
    assert!(error(&own).contains("shard 0 has 1 replica(s)"));
    let cases = [
        (testing::replica("b", 2, 2, 2), "the network has 1 shard(s)"),
        (testing::replica("a", 0, 2, 2), "has the name"),
        (testing::replica("b", 0, 1, 2), "has the address"),
        (testing::replica("b", 0, 2, 1), "has the key"),
        (testing::replica("b c", 0, 2, 2), "a name is made of"),
        (
            testing::replica("b", 0, 2, 2).replace("127.0.0.1:2", "host"),
            "HOST:PORT",
        ),
        (
            testing::replica("b", 0, 2, 2).replace("shard: 0", "shard: first"),
            "shard",
        ),
        (
            testing::replica("b", 0, 2, 2).replace(&testing::key(2), "ed25519:00"),
            "64 hex digits",
        ),
        (
            "  - name: b\n    shard: 0\n    address: h:2\n".to_string(),
            "no 'key'",
        ),
        (
            "  - name: b\n    shard: 0\n    key: k\n    port: 2\n".to_string(),
            "'port' is not a key",
        ),
    ];
    for (replica, says) in cases {
        let err = error(&format!("{one}{replica}"));
        assert!(
            err.contains("line") && err.contains(says),
            "{replica}: {err}"
        );
    }
    let line = error(&format!("{one}{}", testing::replica("a", 0, 2, 2)));
    assert!(line.contains("line 8"), "{line}");
    // Every shard has a replica when any has.
    let two = format!(
        "space: 7x11x13\nedges: 3\nshards: 2\nreplicas:\n{}",
        testing::replica("a", 0, 1, 1)
    );
    assert!(error(&two).contains("none of shard 1"));
}

#[test]
fn what_a_machine_runs_with_is_refused_with_its_line() {
    // A replica on lines 4 to 7, and its setting on line 8.
    let refused = [
        ("ram-budget: lots", "ram-budget"),
        ("gpu-budget: 0", "gpu-budget"),
        ("ram-budget: [1G]", "one value"),
        ("adapter:", "adapter"),
        ("file:", "file"),
        ("identity:", "identity"),
        ("listen: nowhere", "HOST:PORT"),
        ("listen: [0.0.0.0:7001]", "one value"),
        ("colour: red", "'colour' is not a key of a replica"),
    ];
    for (setting, says) in refused {
        let text = format!(
            "space: 7x11x13\nedges: 3\nreplicas:\n{}    {setting}\n",
            testing::replica("0a", 0, 7001, 1)
        );
        let err = error(&text);
        assert!(
            err.contains("line 8") && err.contains(says),
            "{setting}: {err}"
        );
    }
    // The model and the set-up files, on line 3.
    let refused = [
        ("model: [a.wesl, b.wesl]", "one value"),
        ("model:", "model"),
        ("setup: {first: a.wesl}", "setup"),
        ("setup: [a.wesl, [b.wesl]]", "setup"),
        ("setup:", "setup"),
    ];
    for (setting, says) in refused {
        let err = error(&format!("space: 7x11x13\nedges: 3\n{setting}\n"));
        assert!(
            err.contains("line 3") && err.contains(says),
            "{setting}: {err}"
        );
    }
}
