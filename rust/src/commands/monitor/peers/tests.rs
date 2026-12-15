//! Tests of `peers`.

use super::*;

use std::path::PathBuf;

use crate::commands::monitor::testing;

/// Peers that live in this process: each name leads to a monitor, to an error, or to an
/// answer of a kind no monitor gives.
struct FakePeers {
    monitors: Vec<(&'static str, Monitor)>,
}

impl Peers for FakePeers {
    fn list(&self) -> Vec<Peer> {
        let named = self.monitors.iter().map(|(name, _)| *name);
        named
            .chain(["gone", "odd"])
            .map(|name| Peer {
                name: name.to_string(),
                address: format!("{name}.example:7701"),
                key: crate::platform::identity::PublicKey::from_bytes([7; 32]),
            })
            .collect()
    }

    fn ask(&self, name: &str, url: &str) -> Result<Answer, String> {
        if name == "odd" {
            return Ok(Answer {
                status: 200,
                content_type: "text/html".to_string(),
                body: b"<script>".to_vec(),
            });
        }
        let Some((_, monitor)) = self.monitors.iter().find(|(known, _)| *known == name) else {
            return Err("connection refused".to_string());
        };
        let response = monitor.respond_peer(url);
        Ok(Answer {
            status: response.status,
            content_type: response.content_type.to_string(),
            body: response.body,
        })
    }
}

/// A monitor named `here` over `own`, with a peer `there` over `theirs`.
fn linked(own: &[PathBuf], theirs: &[PathBuf]) -> Monitor {
    let peers = FakePeers {
        monitors: vec![("there", testing::monitor(theirs))],
    };
    testing::monitor(own).with_peers(
        "here".to_string(),
        "ed25519:own".to_string(),
        Box::new(peers),
    )
}

#[test]
fn lists_the_files_of_peers_under_their_machine() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (own, theirs) = (
        testing::graph(dir.path(), "own.bin"),
        testing::graph(dir.path(), "their name.bin"),
    );
    let monitor = linked(std::slice::from_ref(&own), std::slice::from_ref(&theirs));
    let list = testing::body_json(&monitor.respond(&testing::get("/api/replicas")));
    let seen: Vec<(&str, &str)> = list
        .as_array()
        .expect("a list")
        .iter()
        .map(|entry| {
            (
                entry["machine"].as_str().expect("machine"),
                entry["name"].as_str().expect("name"),
            )
        })
        .collect();
    assert_eq!(seen, [("here", "own.bin"), ("there", "their name.bin")]);
    assert_eq!(list[0]["shard"], 0);
    assert_eq!(list[0]["shardCount"], 1);
    assert_eq!(list[0]["firstNode"], 0);
    assert_eq!(list[0]["nodeCount"], 6);
    assert_eq!(list[0]["network"], "0000000000000000");
}

#[test]
fn passes_requests_for_a_peers_file_on() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (own, theirs) = (
        testing::graph(dir.path(), "own.bin"),
        testing::graph(dir.path(), "their name.bin"),
    );
    let monitor = linked(&[own], &[theirs]);
    let url = "/api/replicas/their%20name.bin/bytes?machine=there&section=neurons&first=1&count=1";
    let response = monitor.respond(&testing::get(url));
    assert_eq!(response.status, 200);
    assert_eq!(response.content_type, BYTES);
    assert_eq!(response.body, (17..34).collect::<Vec<u8>>());
    // The peer's own refusals come back as they are.
    let url = "/api/replicas/their%20name.bin/bytes?section=outputs&first=0&count=1&machine=there";
    assert_eq!(monitor.respond(&testing::get(url)).status, 404);
    // Without the machine, or with this machine's name, the file is looked for here.
    let local = "/api/replicas/own.bin/bytes?machine=here&section=neurons&first=0&count=1";
    assert_eq!(monitor.respond(&testing::get(local)).status, 200);
    let url = "/api/replicas/their%20name.bin/bytes?section=neurons&first=0&count=1";
    assert_eq!(monitor.respond(&testing::get(url)).status, 404);
}

#[test]
fn a_peer_that_fails_is_reported_and_never_trusted_with_the_page() {
    let dir = tempfile::tempdir().expect("tempdir");
    let own = testing::graph(dir.path(), "own.bin");
    let monitor = linked(&[own], &[]);
    let bytes = |machine: &str| {
        let url =
            format!("/api/replicas/x.bin/bytes?machine={machine}&section=neurons&first=0&count=1");
        monitor.respond(&testing::get(&url))
    };
    let gone = bytes("gone");
    assert_eq!(gone.status, 502);
    let reason = testing::body_json(&gone)["error"]
        .as_str()
        .expect("a reason")
        .to_string();
    assert!(
        reason.contains("gone can't be reached: connection refused"),
        "{reason}"
    );
    let odd = bytes("odd");
    assert_eq!((odd.status, odd.content_type), (502, JSON));

    let machines = testing::body_json(&monitor.respond(&testing::get("/api/machines")));
    let seen: Vec<(&str, bool)> = machines
        .as_array()
        .expect("a list")
        .iter()
        .map(|machine| {
            (
                machine["name"].as_str().expect("name"),
                machine["reachable"].as_bool().expect("reachable"),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("here", true),
            ("there", true),
            ("gone", false),
            ("odd", true)
        ]
    );
    assert_eq!(machines[0]["local"], true);
    assert_eq!(machines[0]["key"], "ed25519:own");
    assert_eq!(machines[2]["error"], "connection refused");
    // The list goes on without the machine that is gone.
    let list = testing::body_json(&monitor.respond(&testing::get("/api/replicas")));
    assert_eq!(list.as_array().expect("a list").len(), 1);
}

#[test]
fn peers_are_answered_about_own_files_only() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (own, theirs) = (
        testing::graph(dir.path(), "own.bin"),
        testing::graph(dir.path(), "theirs.bin"),
    );
    let monitor = linked(&[own], &[theirs]);
    let list = testing::body_json(&monitor.respond_peer("/peer/replicas"));
    assert_eq!(
        list.as_array().expect("a list").len(),
        1,
        "peers' files aren't passed on"
    );
    assert_eq!(monitor.respond_peer("/peer/hello").status, 200);
    let url = "/peer/replicas/own.bin/bytes?section=synapses&first=0&count=1";
    assert_eq!(
        monitor.respond_peer(url).body,
        (191..=200).rev().collect::<Vec<u8>>()
    );
    // A peer can't reach further through this machine, nor into the browser's side.
    let url = "/peer/replicas/theirs.bin/bytes?machine=there&section=neurons&first=0&count=1";
    assert_eq!(monitor.respond_peer(url).status, 404);
    assert_eq!(monitor.respond_peer("/api/replicas").status, 404);
    assert_eq!(monitor.respond_peer("/").status, 404);
}

#[test]
fn a_monitor_alone_is_the_machine_local() {
    let dir = tempfile::tempdir().expect("tempdir");
    let own = testing::graph(dir.path(), "own.bin");
    let monitor = testing::monitor(&[own]);
    let machines = testing::body_json(&monitor.respond(&testing::get("/api/machines")));
    assert_eq!(machines.as_array().expect("a list").len(), 1);
    assert_eq!(machines[0]["name"], "local");
    let url = "/api/replicas/own.bin/bytes?machine=elsewhere&section=neurons&first=0&count=1";
    assert_eq!(monitor.respond(&testing::get(url)).status, 404);
}
