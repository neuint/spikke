//! Tests of `own_files`.

use super::*;

use std::time::Instant;

use crate::commands::monitor::testing;
use crate::domain::format::{Dimensions, Shape};
use crate::domain::synapse_target::heads_bytes;

#[test]
fn lists_files_with_their_space() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = testing::graph(dir.path(), "g.bin");
    let response =
        testing::monitor(std::slice::from_ref(&path)).respond(&testing::get("/api/replicas"));
    assert_eq!(response.status, 200);
    let list = testing::body_json(&response);
    assert_eq!(list[0]["name"], "g.bin");
    assert_eq!(list[0]["sizes"], json!([3, 2]));
    assert_eq!(list[0]["edgesPerNode"], 2);
    assert_eq!(list[0]["running"], false);
    assert_eq!(list[0]["error"], Value::Null);
}

#[test]
fn lists_an_unreadable_file_with_the_reason() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("interrupted.bin");
    let dimensions = Dimensions::try_new(&[3, 2]).expect("a valid space");
    // Never marked complete: the status still says "being written".
    let shape = Shape::try_new(dimensions, 2).expect("shape");
    GraphFile::create_new(&path, shape, heads_bytes(shape.nodes)).expect("create");
    let missing = dir.path().join("missing.bin");
    let list = testing::body_json(
        &testing::monitor(&[path, missing]).respond(&testing::get("/api/replicas")),
    );
    let reason = list[0]["error"].as_str().expect("a reason");
    assert!(reason.contains("interrupted"), "reason: {reason}");
    assert_eq!(list[0]["sizes"], json!([]));
    assert!(
        list[1]["error"]
            .as_str()
            .expect("a reason")
            .contains("opening")
    );
}

#[test]
fn files_with_the_same_name_are_named_by_path() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir(dir.path().join("a")).expect("folder");
    let first = testing::graph(dir.path(), "g.bin");
    let second = testing::graph(&dir.path().join("a"), "g.bin");
    let monitor = testing::monitor(&[first.clone(), second]);
    let list = testing::body_json(&monitor.respond(&testing::get("/api/replicas")));
    assert_eq!(list[0]["name"], first.display().to_string());

    // The web application sends such a name with its slashes escaped.
    let name = first.display().to_string().replace('/', "%2F");
    let url = format!("/api/replicas/{name}/bytes?section=neurons&first=0&count=1");
    assert_eq!(monitor.respond(&testing::get(&url)).status, 200);
}

#[test]
fn reads_whole_records_of_both_sections() {
    let dir = tempfile::tempdir().expect("tempdir");
    let monitor = testing::monitor(&[testing::graph(dir.path(), "g.bin")]);

    let neurons = monitor.respond(&testing::get(
        "/api/replicas/g.bin/bytes?section=neurons&first=2&count=3",
    ));
    assert_eq!(neurons.status, 200);
    assert_eq!(neurons.content_type, BYTES);
    let expected: Vec<u8> = (2 * 17..5 * 17).map(|k| k as u8).collect();
    assert_eq!(neurons.body, expected);

    let synapses = monitor.respond(&testing::get(
        "/api/replicas/g.bin/bytes?section=synapses&first=11&count=1",
    ));
    let expected: Vec<u8> = (11 * 10..12 * 10).map(|k| (200 - k) as u8).collect();
    assert_eq!(synapses.body, expected);
}

#[test]
fn leaves_out_records_past_the_end() {
    let dir = tempfile::tempdir().expect("tempdir");
    let monitor = testing::monitor(&[testing::graph(dir.path(), "g.bin")]);
    let tail = monitor.respond(&testing::get(
        "/api/replicas/g.bin/bytes?section=neurons&first=4&count=100",
    ));
    assert_eq!(tail.status, 200);
    assert_eq!(tail.body.len(), 2 * 17);
    let past = monitor.respond(&testing::get(
        "/api/replicas/g.bin/bytes?section=neurons&first=6&count=1",
    ));
    assert_eq!((past.status, past.body.len()), (200, 0));
    let far = monitor.respond(&testing::get(
        "/api/replicas/g.bin/bytes?section=synapses&first=18446744073709551615&count=1",
    ));
    assert_eq!((far.status, far.body.len()), (200, 0));
}

#[test]
fn refuses_bad_byte_requests() {
    let dir = tempfile::tempdir().expect("tempdir");
    let monitor = testing::monitor(&[testing::graph(dir.path(), "g.bin")]);
    let status = |url: &str| monitor.respond(&testing::get(url)).status;
    assert_eq!(
        status("/api/replicas/g.bin/bytes?section=neurons&first=0&count=61681"),
        400
    );
    assert_eq!(
        status("/api/replicas/g.bin/bytes?section=neurons&first=0&count=61680"),
        200
    );
    assert_eq!(
        status("/api/replicas/g.bin/bytes?section=neurons&first=-1&count=1"),
        400
    );
    assert_eq!(
        status("/api/replicas/g.bin/bytes?section=neurons&count=1"),
        400
    );
    assert_eq!(
        status("/api/replicas/g.bin/bytes?section=header&first=0&count=1"),
        400
    );
    assert_eq!(
        status("/api/replicas/g.bin/bytes?section=inboxes&first=0&count=1"),
        200
    );
    assert_eq!(
        status("/api/replicas/g.bin/bytes?section=outputs&first=0&count=1"),
        404
    );
    assert_eq!(
        status("/api/replicas/other.bin/bytes?section=neurons&first=0&count=1"),
        404
    );
    assert_eq!(status("/api/replicas/g.bin/delete"), 404);
    assert_eq!(status("/api/nothing"), 404);
}

#[test]
fn a_file_held_by_a_run_is_busy() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = testing::graph(dir.path(), "g.bin");
    let monitor = testing::monitor(std::slice::from_ref(&path));
    let run = GraphFile::open(&path).expect("the run's exclusive lock");
    let url = "/api/replicas/g.bin/bytes?section=neurons&first=0&count=1";
    let busy = monitor.respond(&testing::get(url));
    assert_eq!(busy.status, 409);
    assert!(String::from_utf8_lossy(&busy.body).contains("in use"));
    drop(run);
    assert_eq!(monitor.respond(&testing::get(url)).status, 200);
}

#[test]
fn traffic_of_a_file_is_empty() {
    let dir = tempfile::tempdir().expect("tempdir");
    let monitor = testing::monitor(&[testing::graph(dir.path(), "g.bin")]);
    let traffic =
        testing::body_json(&monitor.respond(&testing::get("/api/replicas/g.bin/traffic")));
    assert_eq!(traffic, json!({ "samples": [], "peers": [] }));
}

#[test]
fn a_file_nobody_runs_has_no_history_and_no_events() {
    let dir = tempfile::tempdir().expect("tempdir");
    let monitor = testing::monitor(&[testing::graph(dir.path(), "g.bin")]);
    let history = monitor.respond(&testing::get("/api/replicas/g.bin/traffic?history=minutes"));
    assert_eq!(testing::body_json(&history), json!({ "minutes": [] }));
    let hours = monitor.respond(&testing::get("/api/replicas/g.bin/traffic?history=hours"));
    assert_eq!(hours.status, 400);
    let events = monitor.respond(&testing::get("/api/replicas/g.bin/events?after=7"));
    assert_eq!(
        testing::body_json(&events),
        json!({ "events": [], "next": 0 })
    );
    let events = monitor.respond(&testing::get("/api/replicas/g.bin/events"));
    assert_eq!(events.status, 200);
    // A request that waits comes back when the monitor stops.
    assert!(monitor.may_wait("/api/replicas/g.bin/events?after=0&wait=5"));
    assert!(!monitor.may_wait("/api/replicas/g.bin/events?after=0"));
    assert!(!monitor.may_wait("/api/replicas/g.bin/traffic?wait=5"));
    monitor.stop();
    let waited = Instant::now();
    let events = monitor.respond(&testing::get("/api/replicas/g.bin/events?after=0&wait=5"));
    assert_eq!(
        testing::body_json(&events),
        json!({ "events": [], "next": 0 })
    );
    assert!(waited.elapsed() < Duration::from_secs(2), "it waited on");
    let bad = monitor.respond(&testing::get("/api/replicas/g.bin/events?wait=soon"));
    assert_eq!(bad.status, 400);
    let bad = monitor.respond(&testing::get("/api/replicas/g.bin/events?after=x%20status"));
    assert_eq!(bad.status, 400);
}
