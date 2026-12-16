use super::*;

use crate::domain::manifest::network_file::NetworkFile;
use crate::domain::manifest::testing;

/// A 7 × 11 × 13 network (1001 neurons) in two shards, with `settings` on lines 4 on.
fn read(settings: &str) -> error::Result<NetworkFile> {
    NetworkFile::parse(&format!(
        "space: 7x11x13\nedges: 3\nshards: 2\n{settings}\n"
    ))
}

fn error(settings: &str) -> String {
    match read(settings) {
        Ok(_) => panic!("read without an error: {settings}"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn reads_ranges_indices_and_lists() {
    let file = read("inputs: 0..64\noutputs: [900..1001, 5, 70..72]\nsocket: 127.0.0.1:0")
        .expect("a network file");
    let live = file.live.expect("a socket");
    assert_eq!(live.inputs.ranges(), [Range { start: 0, end: 64 }]);
    assert_eq!(live.outputs.ranges(), &[900..1001, 5..6, 70..72]);
    assert_eq!(live.socket, "127.0.0.1:0".parse().expect("an address"));
    let one = read("outputs: 7\nsocket: '[::1]:9000'").expect("a network file");
    let live = one.live.expect("a socket");
    assert_eq!(live.outputs.ranges(), [Range { start: 7, end: 8 }]);
    assert!(live.inputs.is_empty());
    assert_eq!(live.socket, "[::1]:9000".parse().expect("an address"));
}

#[test]
fn takes_the_default_socket_and_none_without_the_keys() {
    let file = read("inputs: [3]").expect("a network file");
    assert_eq!(
        file.live.expect("a socket").socket.to_string(),
        DEFAULT_SOCKET
    );
    assert_eq!(read("quorum: 1").expect("a network file").live, None);
}

#[test]
fn refuses_what_names_no_neurons_of_the_network() {
    let refused = [
        (
            "inputs: 0..1002",
            "names neuron 1001, and the network has 1001",
        ),
        ("inputs: 1001", "names neuron 1001"),
        ("inputs: [0..4, 2]", "node 2 is named twice"),
        ("outputs: 4..4", "4..4 names no node"),
        ("outputs: [a]", "takes neurons as FIRST..END"),
        ("outputs: {a: 1}", "takes neurons"),
        ("outputs: [[1]]", "takes neurons"),
        (
            "inputs: 1\nsocket: 10.0.0.1:9000",
            "an address of this machine",
        ),
        (
            "inputs: 1\nsocket: localhost:9000",
            "an address of this machine",
        ),
        ("socket: 127.0.0.1:9000", "socket without inputs or outputs"),
    ];
    for (settings, says) in refused {
        let err = error(settings);
        assert!(
            err.contains("line 4") || err.contains("line 5"),
            "{settings}: {err}"
        );
        assert!(err.contains(says), "{settings}: {err}");
    }
}

#[test]
fn refuses_a_socket_beside_replicas() {
    let text = format!("{}inputs: 0..4\n", testing::text());
    let err = NetworkFile::parse(&text)
        .expect_err("replicas and inputs")
        .to_string();
    assert!(
        err.contains("only applies to a run of one process"),
        "{err}"
    );
}
