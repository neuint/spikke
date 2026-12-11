//! End-to-end tests of the `spikke` binary. They need a GPU adapter.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

/// A model in which nothing happens: new records are zero and a tick only adds one to every
/// node's first info byte, so the tests can tell what a run wrote from the bytes alone.
const STILL_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/still.wesl");
/// A model whose results have a closed form; the file says what it does.
const RING_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/ring.wesl");
/// A model that learns, with a closed form: see the file.
const HEBB_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/hebb.wesl");
/// A model whose outputs say where and when: `1 + coordinate 0 + 1000 · tick`.
/// A model whose neurons and synapses do what their version bytes say, and two set-up files that
/// set those; the files say what they do.
const KINDS_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/kinds.wesl");
const KINDS_SETUP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/kinds_setup.wesl");
const KINDS_TENFOLD: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/models/kinds_tenfold.wesl"
);
const ECHO_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/echo.wesl");

/// Runs the binary with `args` and extra environment variables, capturing its output. A job
/// (creating a file or running one) that names no model gets [`STILL_MODEL`]; pass
/// `--model built-in` for the built-in one.
fn spikke(args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut args: Vec<&str> = args.to_vec();
    let job = !matches!(
        args.first(),
        None | Some(&("info" | "monitor" | "key" | "digest" | "sync" | "--help" | "-h"))
    );
    match args.iter().position(|&arg| arg == "--model") {
        // The built-in model is the one used when no model is named.
        Some(at) if args.get(at + 1) == Some(&"built-in") => {
            args.drain(at..at + 2);
        }
        Some(_) => {}
        None if job => args.extend(["--model", STILL_MODEL]),
        None => {}
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_spikke"));
    command.args(args);
    command.env(STATE_DIR, state_dir());
    for (key, value) in env {
        command.env(key, value);
    }
    command.output().expect("spikke binary runs")
}

/// Where runs started by the tests keep their history, in place of the user's state directory.
const STATE_DIR: &str = "SPIKKE_STATE_DIR";

fn state_dir() -> std::path::PathBuf {
    std::env::temp_dir().join("spikke-test-state")
}

/// Bytes of a node record: a version byte, then 16 info bytes.
const NODE_BYTES: usize = 17;
/// Bytes of an edge record of a `SPACE` graph: a version byte, the target's position (a u16 for
/// each of the 3 dimensions), then 5 info bytes.
const EDGE_BYTES: usize = 12;
/// The space most tests use: 7 × 11 × 13 = 1001 nodes.
const SPACE: &str = "7x11x13";
const SPACE_NODES: usize = 1001;
/// Offset of the edge section of a `SPACE` graph file.
/// Size of the file header.
const HEADER: usize = 360;
const EDGE_OFFSET: usize = HEADER + NODE_BYTES * SPACE_NODES;
/// Offset of the inbox section of a `SPACE` graph file with 3 edges per node.
const INBOX_OFFSET: usize = EDGE_OFFSET + SPACE_NODES * 3 * EDGE_BYTES;
/// Length of a `SPACE` graph file with 3 edges per node and one inbox value per node.
const SPACE_FILE_LEN: usize = INBOX_OFFSET + SPACE_NODES * 4;

/// The ticks node `node` counted (its first info byte), read from a whole graph file.
fn node_ticks(file: &[u8], node: usize) -> u8 {
    file[HEADER + NODE_BYTES * node + 1]
}

/// Asserts that every node record of a graph file of `nodes` nodes and `edges_per_node` edges
/// per node counts `ticks` ticks in its first info byte, and that every other byte of the
/// sections is zero (the version bytes too: a tick never writes one), as after `ticks` ticks of
/// [`STILL_MODEL`] over a new file.
fn assert_ticks(file: &[u8], nodes: usize, edges_per_node: usize, ticks: u8, label: &str) {
    let edge_offset = HEADER + NODE_BYTES * nodes;
    // The edge record size is in the header: it follows from the number of dimensions.
    let edge_bytes = u32::from_le_bytes(file[36..40].try_into().expect("4 bytes")) as usize;
    let channels = u32::from_le_bytes(file[88..92].try_into().expect("4 bytes")) as usize;
    let inbox_offset = edge_offset + nodes * edges_per_node * edge_bytes;
    assert_eq!(
        file.len(),
        inbox_offset + nodes * channels * 4,
        "{label}: file length"
    );
    assert!(
        file[inbox_offset..].iter().all(|&b| b == 0),
        "{label}: inboxes"
    );
    for (node, record) in file[HEADER..edge_offset]
        .chunks_exact(NODE_BYTES)
        .enumerate()
    {
        assert_eq!(record[0], 0, "{label}: version of node {node}");
        assert_eq!(record[1], ticks, "{label}: ticks of node {node}");
        assert!(
            record[2..].iter().all(|&b| b == 0),
            "{label}: info of node {node}"
        );
    }
    assert!(
        file[edge_offset..inbox_offset].iter().all(|&b| b == 0),
        "{label}: edges"
    );
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn path_str(path: &Path) -> &str {
    path.to_str().expect("temp paths are UTF-8")
}

/// Asserts that the run succeeded and that its stdout contains `expected`.
fn assert_success_with(output: &Output, expected: &str) {
    let stdout = text(&output.stdout);
    assert!(
        output.status.success(),
        "exit {:?}\nstdout:\n{stdout}\nstderr:\n{}",
        output.status,
        text(&output.stderr)
    );
    assert!(
        stdout.contains(expected),
        "missing {expected:?} in:\n{stdout}"
    );
}

/// Asserts that the run failed and that its stderr contains `expected`.
fn assert_failure_with(output: &Output, expected: &str) {
    let stderr = text(&output.stderr);
    assert!(
        !output.status.success(),
        "should fail\nstdout:\n{}\nstderr:\n{stderr}",
        text(&output.stdout)
    );
    assert!(
        stderr.contains(expected),
        "missing {expected:?} in:\n{stderr}"
    );
}

const FILE_TIER: [&str; 4] = ["--gpu-budget", "3200", "--ram-budget", "16K"];

#[test]
fn all_tiers_write_identical_files() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = dir.path().join("a.bin");
    let b = dir.path().join("b.bin");
    let c = dir.path().join("c.bin");

    let output = spikke(&[SPACE, "3", path_str(&a)], &[]);
    assert_success_with(&output, "tier: gpu");
    assert_success_with(&output, "1001 nodes (7x11x13 space) × 3 edges per node");
    let output = spikke(&[SPACE, "3", path_str(&b), "--gpu-budget", "3200"], &[]);
    assert_success_with(&output, "tier: ram");
    let mut args = vec![SPACE, "3", path_str(&c)];
    args.extend(FILE_TIER);
    let output = spikke(&args, &[]);
    assert_success_with(&output, "tier: file");

    let bytes_a = fs::read(&a).expect("read a");
    let bytes_b = fs::read(&b).expect("read b");
    let bytes_c = fs::read(&c).expect("read c");
    assert_eq!(bytes_a.len(), SPACE_FILE_LEN);
    // Each file is a network of its own: only the network id (bytes 72..80) may differ.
    let without_id = |bytes: &[u8]| [&bytes[..72], &bytes[80..]].concat();
    assert!(
        without_id(&bytes_a) == without_id(&bytes_b),
        "gpu and ram tier files differ"
    );
    assert!(
        without_id(&bytes_a) == without_id(&bytes_c),
        "gpu and file tier files differ"
    );
    assert_ne!(
        bytes_a[72..80],
        bytes_b[72..80],
        "two new networks share an id"
    );
    assert_eq!(bytes_a[12..16], [0, 0, 0, 0], "status must be complete");
    assert_success_with(&output, "nodes created (GPU time ");
    assert_ticks(&bytes_a, SPACE_NODES, 3, 0, "new file");
}

#[test]
fn five_dimensional_space_in_ram_and_file_tiers() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut files = Vec::new();
    for (name, options) in [
        ("r.bin", &["--gpu-budget", "3200"][..]),
        ("f.bin", &FILE_TIER),
    ] {
        let out = dir.path().join(name);
        let mut args = vec!["2x3x5x7x11", "2", path_str(&out), "--network", "7"];
        args.extend(options);
        assert_success_with(&spikke(&args, &[]), "2310 nodes (2x3x5x7x11 space)");
        files.push(fs::read(&out).expect("read"));
    }
    assert!(files[0] == files[1], "ram and file tier files differ");
    // The number of dimensions, then a size for each of them and 1 for the rest of the room.
    assert_eq!(&files[0][40..44], &[5, 0, 0, 0]);
    assert_eq!(
        &files[0][104..124],
        &[2, 0, 0, 0, 3, 0, 0, 0, 5, 0, 0, 0, 7, 0, 0, 0, 11, 0, 0, 0]
    );
    for size in files[0][124..HEADER].chunks_exact(4) {
        assert_eq!(size, &[1, 0, 0, 0], "a dimension the space doesn't use");
    }
    assert_ticks(&files[0], 2310, 2, 0, "5-D file");
}

#[test]
fn refuses_bad_space() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("g.bin");
    for (space, expected) in [
        ("7x0", "outside 1..=65536"),
        ("70000", "outside 1..=65536"),
        // 65 sizes: more than a network of fewer than 2^64 nodes can use.
        (&["2"; 65].join("x")[..], "63 dimensions"),
        // 64 dimensions of 2 points are 2^64 nodes.
        (&["2"; 64].join("x")[..], "2^64 nodes or more"),
        ("65536x65536x65536x65536", "2^64 nodes or more"),
        ("7*11", "joined by 'x'"),
    ] {
        assert_failure_with(&spikke(&[space, "3", path_str(&out)], &[]), expected);
        assert!(!out.exists(), "{space}: a refused run created a file");
    }
}

#[test]
fn unknown_adapter_creates_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("g.bin");
    let output = spikke(
        &["10", "2", path_str(&out), "--adapter", "no-such-gpu-xyz"],
        &[],
    );
    assert_failure_with(&output, "no adapter matches \"no-such-gpu-xyz\"");
    assert!(!out.exists(), "a refused run created {}", out.display());
}

#[test]
fn selected_adapter_is_used() {
    let info = spikke(&["info"], &[]);
    assert_success_with(&info, "Adapter 0: ");
    let stdout = text(&info.stdout);
    let line = stdout
        .lines()
        .find_map(|line| line.strip_prefix("Adapter 0: "))
        .expect("info lists adapter 0");
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("g.bin");
    let output = spikke(&["10", "2", path_str(&out), "--adapter", line], &[]);
    assert_success_with(&output, &format!("Using {line}"));
}

#[test]
fn refuses_existing_out() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = dir.path().join("a.bin");
    assert_success_with(&spikke(&[SPACE, "3", path_str(&a)], &[]), "done:");
    let before = fs::read(&a).expect("read");

    let output = spikke(&["10", "2", path_str(&a)], &[]);
    assert_failure_with(&output, "exists");
    assert!(
        fs::read(&a).expect("read") == before,
        "existing file changed"
    );
}

#[test]
fn refuses_out_in_missing_folder() {
    let dir = tempfile::tempdir().expect("tempdir");
    let missing = dir.path().join("nope");
    let out = missing.join("a.bin");

    let output = spikke(&[SPACE, "3", path_str(&out)], &[]);
    assert_failure_with(&output, "doesn't exist");
    assert!(!missing.exists(), "folder was created");
}

#[test]
fn refuses_new_out_without_disk_space() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("n.bin");

    let output = spikke(
        &["1000", "3", path_str(&out)],
        &[("SPIKKE_TEST_FREE_DISK_BYTES", "10")],
    );
    assert_failure_with(&output, "free on its disk");
    assert!(!out.exists(), "file was created");
}

#[test]
fn interrupted_new_file_is_removed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("c.bin");
    let mut args = vec![SPACE, "3", path_str(&out)];
    args.extend(FILE_TIER);

    let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", "3")]);
    assert_failure_with(&output, "was not created");
    assert!(!out.exists(), "interrupted file was left behind");
}

/// Creates a `SPACE` graph with 3 edges per node at `path` (GPU tier) and returns its bytes.
fn create_graph(path: &Path) -> Vec<u8> {
    assert_success_with(&spikke(&[SPACE, "3", path_str(path)], &[]), "done:");
    fs::read(path).expect("read new graph")
}

/// Asserts that the in-place run succeeded and printed the overwrite warning.
fn assert_overwrote(output: &Output) {
    assert_success_with(output, "overwritten in");
    let stderr = text(&output.stderr);
    assert!(
        stderr.contains("WARNING: ") && stderr.contains("being overwritten"),
        "missing overwrite warning in:\n{stderr}"
    );
}

#[test]
fn processing_in_place_counts_runs_across_tiers() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    create_graph(&g);

    assert_overwrote(&spikke(&[path_str(&g)], &[]));
    let mut args = vec![path_str(&g)];
    args.extend(FILE_TIER);
    let output = spikke(&args, &[]);
    assert_overwrote(&output);
    assert!(text(&output.stdout).contains("tier: file"));

    let bytes = fs::read(&g).expect("read");
    assert_ticks(&bytes, SPACE_NODES, 3, 2, "after two runs in place");
    assert_eq!(bytes[80..88], 2u64.to_le_bytes(), "tick count");
    assert_eq!(bytes[12..16], [0, 0, 0, 0], "status must be complete");
}

/// Pattern for byte `k` of the node and edge sections; it takes every value, 255 included (a
/// count that wraps to 0).
fn pattern_byte(k: usize) -> u8 {
    (k.wrapping_mul(31).wrapping_add(7) % 256) as u8
}

/// Rewrites both sections of a `SPACE` graph file with [`pattern_byte`], so a run that drops or
/// misplaces any byte is caught.
fn fill_with_pattern(bytes: &mut [u8]) {
    for (k, byte) in bytes[HEADER..].iter_mut().enumerate() {
        *byte = pattern_byte(k);
    }
}

/// Asserts that one tick over a [`fill_with_pattern`] file incremented the first info byte of
/// every node and kept every other byte of the nodes and the edges, the version bytes too. The inboxes were read, and hold what
/// was sent in the tick: nothing.
fn assert_pattern_processed_once(bytes: &[u8], label: &str) {
    assert_eq!(
        bytes[12..16],
        [0, 0, 0, 0],
        "{label}: status must be complete"
    );
    let mut expected: Vec<u8> = (0..bytes.len() - HEADER).map(pattern_byte).collect();
    for record in expected[..EDGE_OFFSET - HEADER].chunks_exact_mut(NODE_BYTES) {
        record[1] = record[1].wrapping_add(1);
    }
    expected[INBOX_OFFSET - HEADER..].fill(0);
    for (k, (&got, &want)) in bytes[HEADER..].iter().zip(&expected).enumerate() {
        assert_eq!(got, want, "{label}: byte {k} of the sections");
    }
}

#[test]
fn processing_in_place_counts_ticks_and_keeps_data_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let mut pattern = create_graph(&g);
    fill_with_pattern(&mut pattern);

    let tiers: [(&str, &[&str]); 5] = [
        ("tier: gpu", &[]),
        ("tier: ram", &["--gpu-budget", "3200"]),
        ("tier: file", &FILE_TIER),
        // One node per chunk: every chunk's 17 node bytes are padded on upload.
        ("tier: ram", &["--gpu-budget", "65"]),
        ("tier: file", &["--gpu-budget", "65", "--ram-budget", "1K"]),
    ];
    for (tier, options) in tiers {
        fs::write(&g, &pattern).expect("write pattern");
        let mut args = vec![path_str(&g)];
        args.extend(options);
        let output = spikke(&args, &[]);
        assert_overwrote(&output);
        assert!(text(&output.stdout).contains(tier), "expected {tier}");
        let label = format!("{tier} {options:?}");
        assert_pattern_processed_once(&fs::read(&g).expect("read"), &label);
    }
}

#[test]
fn refuses_damaged_files() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let good = create_graph(&g);

    let damaged: [(&str, Vec<u8>); 5] = [
        ("truncated or damaged", good[..good.len() - 1].to_vec()),
        ("unsupported graph file version 1", {
            let mut bytes = good.clone();
            bytes[8] = 1;
            bytes
        }),
        ("its dimensions don't make a space of 1001 nodes", {
            let mut bytes = good.clone();
            bytes[40] = 8; // 8 × 11 × 13 = 1144 nodes
            bytes
        }),
        ("not a spikke graph file", {
            let mut bytes = good.clone();
            bytes[0..8].copy_from_slice(b"NOTSPIKE");
            bytes
        }),
        ("interrupted while writing this file", {
            let mut bytes = good.clone();
            bytes[12] = 1;
            bytes
        }),
    ];
    for (expected, bytes) in damaged {
        fs::write(&g, &bytes).expect("write damaged file");
        assert_failure_with(&spikke(&[path_str(&g)], &[]), expected);
        assert!(
            fs::read(&g).expect("read") == bytes,
            "{expected}: file changed"
        );
    }
}

#[test]
fn refuses_low_disk_unless_allowed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let before = create_graph(&g);
    let low_disk = [("SPIKKE_TEST_FREE_DISK_BYTES", "10")];

    let output = spikke(&[path_str(&g)], &low_disk);
    assert_failure_with(&output, "--allow-low-disk");
    assert_failure_with(&output, "free to be overwritten safely");
    assert!(fs::read(&g).expect("read") == before, "file changed");

    let output = spikke(&[path_str(&g), "--allow-low-disk"], &low_disk);
    assert_overwrote(&output);
    let stderr = text(&output.stderr);
    assert!(stderr.contains("disk may also fill up"), "{stderr}");
}

#[test]
fn refuses_read_only_file() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let before = create_graph(&g);
    fs::set_permissions(&g, fs::Permissions::from_mode(0o444)).expect("chmod");
    if fs::OpenOptions::new().write(true).open(&g).is_ok() {
        // Running as root: permissions don't stop writes, so there is nothing to test.
        return;
    }

    let output = spikke(&[path_str(&g)], &[]);
    assert_failure_with(&output, "opening ");
    assert_failure_with(&output, "g.bin: Permission denied");
    assert!(fs::read(&g).expect("read") == before, "file changed");
}

#[test]
fn ctrl_c_ends_a_run_at_the_end_of_the_tick_it_came_in() {
    let dir = tempfile::tempdir().expect("tempdir");
    // The file tier counts 17 chunk steps a tick: step 20 is inside the second tick, where the
    // file is partly a tick ahead. The ram tier's step 1 is inside the first.
    for (tier, options, step, reached) in [
        ("file", &FILE_TIER[..], "20", 2u8),
        ("ram", &RAM_TIER[..], "1", 1u8),
    ] {
        let g = dir.path().join(format!("{tier}.bin"));
        create_graph(&g);
        let mut args = vec![path_str(&g), "--ticks", "3"];
        args.extend(options);
        let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", step)]);
        assert_success_with(&output, &format!("tier: {tier}"));
        assert_success_with(
            &output,
            &format!("stopped by Ctrl-C after {reached} of 3 ticks"),
        );
        assert_success_with(&output, &format!("now at tick {reached},"));
        let bytes = fs::read(&g).expect("read");
        assert_complete_after_runs(&bytes, reached);
        assert_eq!(
            bytes[80..88],
            u64::from(reached).to_le_bytes(),
            "tick count"
        );
        // The file runs on from there.
        assert_success_with(&spikke(&[path_str(&g)], &[]), "done:");
    }
}

#[test]
fn ctrl_c_ends_shards_run_together_at_the_same_tick() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), RING_MODEL, "c9");
    let mut args: Vec<&str> = parts.iter().map(String::as_str).collect();
    args.extend(["--ticks", "5", "--model", RING_MODEL]);
    // Each of the three parts is one chunk: step 4 is the first part's second tick.
    let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", "4")]);
    assert_success_with(&output, "stopped by Ctrl-C after 2 of 5 ticks");
    let run = [&whole[..], "--ticks", "2", "--model", RING_MODEL];
    assert_success_with(&spikke(&run, &[]), "done:");
    let whole_bytes = fs::read(&whole).expect("read whole");
    assert!(
        stitch(&parts, 2) == whole_bytes[HEADER..],
        "the parts differ from the whole network after 2 ticks"
    );
}

const RAM_TIER: [&str; 2] = ["--gpu-budget", "3200"];

/// Asserts that `bytes` is a complete `SPACE` graph with 3 edges per node whose nodes have all
/// been through `runs` ticks.
fn assert_complete_after_runs(bytes: &[u8], runs: u8) {
    assert_eq!(bytes[12..16], [0, 0, 0, 0], "status must be complete");
    assert_ticks(bytes, SPACE_NODES, 3, runs, "complete file");
}

// The file tier counts one step per chunk (17 chunks here); the gpu and ram tiers count each
// chunk once when processed and once when written (34 steps). A Ctrl-C after the last step
// comes after every byte is written, so the run finishes.

#[test]
fn interrupt_after_last_chunk_keeps_new_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (tier, options, steps) in [("file", &FILE_TIER[..], "17"), ("ram", &RAM_TIER[..], "34")] {
        let out = dir.path().join(format!("{tier}.bin"));
        let mut args = vec![SPACE, "3", path_str(&out)];
        args.extend(options);
        let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", steps)]);
        assert_success_with(&output, &format!("tier: {tier}"));
        assert_success_with(&output, "done:");
        assert_complete_after_runs(&fs::read(&out).expect("read"), 0);
    }
}

#[test]
fn interrupt_after_last_chunk_keeps_overwritten_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (tier, options, steps) in [("file", &FILE_TIER[..], "17"), ("ram", &RAM_TIER[..], "34")] {
        let g = dir.path().join(format!("{tier}.bin"));
        create_graph(&g);
        let mut args = vec![path_str(&g)];
        args.extend(options);
        let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", steps)]);
        assert_overwrote(&output);
        assert!(text(&output.stdout).contains(&format!("tier: {tier}")));
        assert_complete_after_runs(&fs::read(&g).expect("read"), 1);
    }
}

#[test]
fn interrupt_while_writing_ram_tier_overwrite_marks_file_corrupted() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    create_graph(&g);
    let mut args = vec![path_str(&g)];
    args.extend(RAM_TIER);

    // 17 chunks processed, then 2 written.
    let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", "19")]);
    assert_failure_with(&output, "is corrupted (2 of 17 chunks done)");
    let bytes = fs::read(&g).expect("read");
    assert_eq!(bytes[12], 1, "status must stay 1");
    // Chunks hold 60 nodes: the first two are written with the new count, the rest not.
    for (node, runs) in [(0, 1), (119, 1), (120, 0), (1000, 0)] {
        assert_eq!(node_ticks(&bytes, node), runs, "ticks of node {node}");
    }
}

#[test]
fn interrupt_while_processing_new_file_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("n.bin");
    let mut args = vec![SPACE, "3", path_str(&out)];
    args.extend(RAM_TIER);

    let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", "17")]);
    assert_failure_with(&output, "interrupted: nothing was written");
    assert!(!out.exists(), "file was created");
}

/// What the first Ctrl-C prints at once.
const STOPPING: &str = "stopping after the current step";

/// Asserts that the run was quit by a second Ctrl-C (exit status 130) after acknowledging the
/// first, and that its stderr contains `expected`.
fn assert_quit_with(output: &Output, expected: &str) {
    let stderr = text(&output.stderr);
    assert_eq!(output.status.code(), Some(130), "stderr:\n{stderr}");
    assert!(
        stderr.contains(STOPPING),
        "missing {STOPPING:?} in:\n{stderr}"
    );
    assert!(
        stderr.contains(expected),
        "missing {expected:?} in:\n{stderr}"
    );
}

#[test]
fn first_interrupt_is_acknowledged_at_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("n.bin");
    let mut args = vec![SPACE, "3", path_str(&out)];
    args.extend(FILE_TIER);

    let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", "3")]);
    assert_failure_with(&output, STOPPING);
    assert_failure_with(&output, "press Ctrl-C again to quit now");
}

#[test]
fn second_interrupt_removes_incomplete_new_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (tier, options, steps) in [("file", &FILE_TIER[..], "3"), ("ram", &RAM_TIER[..], "19")] {
        let out = dir.path().join(format!("{tier}.bin"));
        let mut args = vec![SPACE, "3", path_str(&out)];
        args.extend(options);
        let output = spikke(&args, &[("SPIKKE_TEST_QUIT_AFTER_CHUNKS", steps)]);
        assert_quit_with(&output, "was not created");
        assert!(
            !out.exists(),
            "{tier} tier: incomplete file was left behind"
        );
    }
}

#[test]
fn second_interrupt_while_overwriting_reports_corrupted_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    create_graph(&g);
    let mut args = vec![path_str(&g)];
    args.extend(FILE_TIER);

    let output = spikke(&args, &[("SPIKKE_TEST_QUIT_AFTER_CHUNKS", "3")]);
    assert_quit_with(&output, "g.bin is corrupted");
    assert_eq!(fs::read(&g).expect("read")[12], 1, "status must stay 1");
}

#[test]
fn second_interrupt_before_overwrite_reports_unchanged_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let before = create_graph(&g);
    let mut args = vec![path_str(&g)];
    args.extend(RAM_TIER);

    let output = spikke(&args, &[("SPIKKE_TEST_QUIT_AFTER_CHUNKS", "1")]);
    assert_quit_with(&output, "g.bin unchanged");
    assert!(fs::read(&g).expect("read") == before, "file changed");
}

#[test]
fn refuses_file_in_use_by_another_run() {
    use rustix::fs::{FlockOperation, flock};

    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let before = create_graph(&g);
    // Holds the same lock a running spikke takes, as long as `held` is open.
    let held = fs::File::open(&g).expect("open");
    flock(&held, FlockOperation::NonBlockingLockExclusive).expect("lock");

    for options in [&[][..], &FILE_TIER[..]] {
        let mut args = vec![path_str(&g)];
        args.extend(options);
        let output = spikke(&args, &[]);
        assert_failure_with(&output, "g.bin is in use by another spikke run");
        assert!(fs::read(&g).expect("read") == before, "file changed");
    }

    drop(held);
    assert_overwrote(&spikke(&[path_str(&g)], &[]));
}

#[test]
fn refuses_directory_as_path() {
    let dir = tempfile::tempdir().expect("tempdir");
    let folder = dir.path().join("graphs");
    fs::create_dir(&folder).expect("mkdir");

    let output = spikke(&[path_str(&folder)], &[]);
    assert_failure_with(&output, "graphs: Is a directory");
}

/// A running `spikke monitor`, killed when dropped.
struct RunningMonitor {
    child: std::process::Child,
    /// `127.0.0.1:PORT`.
    address: String,
    token: String,
}

impl RunningMonitor {
    /// Starts the monitor on a free port over `paths` (and any options among them) and reads
    /// its link from the output.
    fn start(paths: &[&str]) -> RunningMonitor {
        use std::io::{BufRead, BufReader};
        use std::process::Stdio;

        let mut child = Command::new(env!("CARGO_BIN_EXE_spikke"))
            .env(STATE_DIR, state_dir())
            .arg("monitor")
            .args(paths)
            .stdout(Stdio::piped())
            .spawn()
            .expect("spikke binary runs");
        let stdout = child.stdout.take().expect("stdout is piped");
        let link = BufReader::new(stdout)
            .lines()
            .map_while(Result::ok)
            .find_map(|line| line.strip_prefix("open http://").map(str::to_string))
            .expect("the monitor prints its link");
        let (address, token) = link
            .split_once("/?token=")
            .expect("the link carries the token");
        RunningMonitor {
            child,
            address: address.to_string(),
            token: token.to_string(),
        }
    }

    /// Sends one GET request and returns the status code and the body.
    fn get(&self, path: &str, token: Option<&str>) -> (u16, Vec<u8>) {
        use std::io::{Read, Write};
        use std::net::TcpStream;

        let mut stream = TcpStream::connect(&self.address).expect("the monitor listens");
        let authorization = token.map_or(String::new(), |token| {
            format!("Authorization: Bearer {token}\r\n")
        });
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {}\r\n{authorization}Connection: close\r\n\r\n",
            self.address
        );
        stream.write_all(request.as_bytes()).expect("send");
        let mut response = Vec::new();
        stream.read_to_end(&mut response).expect("receive");
        let head_end = response
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .expect("a complete response head");
        let head = text(&response[..head_end]);
        let status: u16 = head
            .split_whitespace()
            .nth(1)
            .and_then(|code| code.parse().ok())
            .unwrap_or_else(|| panic!("no status code in response head: {head}"));
        (status, response[head_end + 4..].to_vec())
    }
}

impl Drop for RunningMonitor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn monitor_serves_the_page_and_the_bytes_of_a_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let graph = dir.path().join("g.bin");
    assert_success_with(&spikke(&[SPACE, "3", path_str(&graph)], &[]), "tier: gpu");
    let file = fs::read(&graph).expect("read graph");

    let monitor = RunningMonitor::start(&[path_str(&graph)]);
    let token = Some(monitor.token.as_str());
    assert_eq!(monitor.token.len(), 32, "token: {}", monitor.token);

    let (status, page) = monitor.get("/", None);
    assert_eq!(status, 200);
    assert!(
        text(&page).contains("<!doctype html>"),
        "page: {}",
        text(&page)
    );

    let (status, list) = monitor.get("/api/replicas", token);
    assert_eq!(status, 200);
    let list = text(&list);
    assert!(list.contains("\"name\":\"g.bin\""), "list: {list}");
    assert!(list.contains("\"sizes\":[7,11,13]"), "list: {list}");
    assert!(list.contains("\"edgesPerNode\":3"), "list: {list}");

    let (status, neurons) = monitor.get(
        "/api/replicas/g.bin/bytes?section=neurons&first=1000&count=5",
        token,
    );
    assert_eq!(status, 200);
    assert_eq!(
        neurons,
        file[HEADER + 1000 * NODE_BYTES..EDGE_OFFSET],
        "last neuron"
    );

    let (status, synapses) = monitor.get(
        "/api/replicas/g.bin/bytes?section=synapses&first=7&count=2",
        token,
    );
    assert_eq!(status, 200);
    let from = EDGE_OFFSET + 7 * EDGE_BYTES;
    assert_eq!(synapses, file[from..from + 2 * EDGE_BYTES]);

    assert_eq!(monitor.get("/api/replicas", None).0, 401);
    assert_eq!(monitor.get("/api/replicas", Some("wrong")).0, 401);
    assert_eq!(
        fs::read(&graph).expect("read graph"),
        file,
        "the monitor only reads"
    );
}

#[test]
fn monitor_does_not_keep_a_run_off_the_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let graph = dir.path().join("g.bin");
    assert_success_with(&spikke(&[SPACE, "3", path_str(&graph)], &[]), "tier: gpu");

    let monitor = RunningMonitor::start(&[path_str(&graph)]);
    let token = Some(monitor.token.as_str());
    assert_eq!(monitor.get("/api/replicas", token).0, 200);

    // The monitor holds no lock between requests, so a run can take the file.
    assert_success_with(&spikke(&[path_str(&graph)], &[]), "nodes processed");
    let (status, neuron) = monitor.get(
        "/api/replicas/g.bin/bytes?section=neurons&first=0&count=1",
        token,
    );
    assert_eq!(status, 200);
    assert_eq!(neuron[..2], [0, 1], "the monitor reads what the run wrote");
}

#[test]
fn monitor_refuses_a_port_in_use() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
    let port = listener.local_addr().expect("address").port().to_string();
    let output = spikke(&["monitor", "--port", &port], &[]);
    assert_failure_with(&output, &format!("listening on 127.0.0.1:{port}"));
}

/// A loopback address nothing listens on right now, and that no other test of this run was
/// given: tests run at the same time, and a port the system hands out once it may hand out
/// again as soon as it is free.
fn free_address() -> String {
    use std::sync::atomic::{AtomicU16, Ordering};
    static NEXT: AtomicU16 = AtomicU16::new(0);
    // Below the ports the system picks from by itself, and apart for runs at the same time.
    let base = 20_000 + (std::process::id() % 200) as u16 * 100;
    loop {
        let port = base + NEXT.fetch_add(1, Ordering::SeqCst) % 100;
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return format!("127.0.0.1:{port}");
        }
    }
}

/// Makes a key pair in `path` and returns its public key.
fn new_key(path: &Path) -> String {
    let output = spikke(&["key", "new", path_str(path)], &[]);
    assert_success_with(&output, "keep it secret");
    let key = text(&output.stdout)
        .lines()
        .find(|line| line.starts_with("ed25519:"))
        .expect("the public key is printed")
        .to_string();
    assert_success_with(&spikke(&["key", "show", path_str(path)], &[]), &key);
    key
}

#[test]
fn shards_are_parts_of_one_network() {
    let dir = tempfile::tempdir().expect("tempdir");
    let whole = dir.path().join("whole.bin");
    assert_success_with(
        &spikke(&[SPACE, "3", path_str(&whole), "--network", "ab"], &[]),
        "network 00000000000000ab",
    );
    let whole = fs::read(&whole).expect("read");
    // 1001 nodes in 3 shards: 333, 334 and 334.
    let mut nodes: Vec<u8> = Vec::new();
    let mut edges: Vec<u8> = Vec::new();
    let mut inboxes: Vec<u8> = Vec::new();
    for (shard, range) in [(0, "0..333"), (1, "333..667"), (2, "667..1001")] {
        let path = dir.path().join(format!("part{shard}.bin"));
        let shard = format!("{shard}/3");
        let output = spikke(
            &[
                SPACE,
                "3",
                path_str(&path),
                "--shard",
                &shard,
                "--network",
                "ab",
            ],
            &[],
        );
        let line = format!("network 00000000000000ab, shard {shard}: nodes {range} of 1001");
        assert_success_with(&output, &line);
        // A part can be processed in place like a whole file.
        assert_success_with(&spikke(&[path_str(&path)], &[]), "done:");
        let bytes = fs::read(&path).expect("read");
        assert_eq!(
            bytes[40..44],
            whole[40..44],
            "a part records the whole space's dimensions"
        );
        assert_eq!(
            bytes[104..HEADER],
            whole[104..HEADER],
            "a part records the whole space"
        );
        assert_eq!(
            bytes[72..80],
            whole[72..80],
            "the parts share the network id"
        );
        let count = u64::from_le_bytes(bytes[16..24].try_into().expect("8 bytes")) as usize;
        let edge_offset = HEADER + count * NODE_BYTES;
        nodes.extend_from_slice(&bytes[HEADER..edge_offset]);
        let inbox_offset = edge_offset + count * 3 * EDGE_BYTES;
        edges.extend_from_slice(&bytes[edge_offset..inbox_offset]);
        inboxes.extend_from_slice(&bytes[inbox_offset..]);
    }
    // Together the parts are the whole network, one tick ahead of the whole file.
    let stitched = [&whole[..HEADER], &nodes[..], &edges[..], &inboxes[..]].concat();
    assert_eq!(
        stitched.len(),
        whole.len(),
        "the parts cover the space exactly"
    );
    assert_ticks(&stitched, SPACE_NODES, 3, 1, "stitched parts");

    assert_failure_with(
        &spikke(
            &[
                "2",
                "1",
                path_str(&dir.path().join("x.bin")),
                "--shard",
                "0/3",
            ],
            &[],
        ),
        "would be empty",
    );
}

#[test]
fn two_monitors_show_each_other_the_parts_of_a_network() {
    let dir = tempfile::tempdir().expect("tempdir");
    let part = |shard: &str| {
        let path = dir.path().join(format!("part{}.bin", &shard[..1]));
        let output = spikke(
            &[
                SPACE,
                "3",
                path_str(&path),
                "--shard",
                shard,
                "--network",
                "c0ffee",
            ],
            &[],
        );
        assert_success_with(&output, "done:");
        path
    };
    let (part0, part1) = (part("0/2"), part("1/2"));
    let (key_a, key_b) = (dir.path().join("a.key"), dir.path().join("b.key"));
    let (public_a, public_b) = (new_key(&key_a), new_key(&key_b));
    let (listen_a, listen_b) = (free_address(), free_address());
    let (peers_a, peers_b) = (dir.path().join("a.peers"), dir.path().join("b.peers"));
    fs::write(&peers_a, format!("b {listen_b} {public_b}\n")).expect("write peers");
    fs::write(
        &peers_b,
        format!("a {listen_a} {public_a} # the other one\n"),
    )
    .expect("write");

    let start = |file: &Path, key: &Path, listen: &str, peers: &Path, name: &str| {
        RunningMonitor::start(&[
            path_str(file),
            "--identity",
            path_str(key),
            "--listen",
            listen,
            "--peers",
            path_str(peers),
            "--name",
            name,
        ])
    };
    let a = start(&part0, &key_a, &listen_a, &peers_a, "a");
    let b = start(&part1, &key_b, &listen_b, &peers_b, "b");

    // Either monitor lists both parts, each under the machine that holds it.
    for monitor in [&a, &b] {
        let (status, list) = monitor.get("/api/replicas", Some(&monitor.token));
        assert_eq!(status, 200);
        let list = text(&list);
        for expected in [
            r#""name":"part0.bin""#,
            r#""name":"part1.bin""#,
            r#""machine":"a""#,
            r#""machine":"b""#,
            r#""network":"0000000000c0ffee""#,
            r#""firstNode":500"#,
            r#""shardCount":2"#,
        ] {
            assert!(list.contains(expected), "no {expected} in {list}");
        }
        let (status, machines) = monitor.get("/api/machines", Some(&monitor.token));
        assert_eq!(status, 200);
        let machines = text(&machines);
        assert!(!machines.contains(r#""reachable":false"#), "{machines}");
        assert!(
            machines.contains(&public_a) && machines.contains(&public_b),
            "{machines}"
        );
    }

    // Monitor a serves the bytes of the part on machine b: the last neuron of the network.
    let file = fs::read(&part1).expect("read part");
    let (status, neuron) = a.get(
        "/api/replicas/part1.bin/bytes?machine=b&section=neurons&first=500&count=1",
        Some(&a.token),
    );
    assert_eq!(status, 200);
    assert_eq!(
        neuron,
        file[HEADER + 500 * NODE_BYTES..HEADER + 501 * NODE_BYTES]
    );
    // Its own part needs no machine, and a part it doesn't hold is not found locally.
    let (status, _) = a.get(
        "/api/replicas/part0.bin/bytes?machine=a&section=neurons&first=0&count=1",
        Some(&a.token),
    );
    assert_eq!(status, 200);
    let (status, _) = a.get(
        "/api/replicas/part1.bin/bytes?section=neurons&first=0&count=1",
        Some(&a.token),
    );
    assert_eq!(status, 404);

    // With b gone, a still shows its own part and says that b can't be reached.
    drop(b);
    let (status, list) = a.get("/api/replicas", Some(&a.token));
    assert_eq!(status, 200);
    let list = text(&list);
    assert!(
        list.contains("part0.bin") && !list.contains("part1.bin"),
        "{list}"
    );
    let (_, machines) = a.get("/api/machines", Some(&a.token));
    assert!(
        text(&machines).contains(r#""reachable":false"#),
        "{}",
        text(&machines)
    );
    let (status, _) = a.get(
        "/api/replicas/part1.bin/bytes?machine=b&section=neurons&first=0&count=1",
        Some(&a.token),
    );
    assert_eq!(status, 502);
}

#[test]
fn a_monitor_without_the_listed_key_is_shown_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let graph = dir.path().join("g.bin");
    assert_success_with(&spikke(&["10", "2", path_str(&graph)], &[]), "done:");
    let (key_a, key_b, key_c) = (
        dir.path().join("a.key"),
        dir.path().join("b.key"),
        dir.path().join("c.key"),
    );
    let (public_a, public_b) = (new_key(&key_a), new_key(&key_b));
    new_key(&key_c);
    let listen_a = free_address();
    let peers_a = dir.path().join("a.peers");
    fs::write(&peers_a, format!("b 127.0.0.1:1 {public_b}\n")).expect("write peers");
    let peers_c = dir.path().join("c.peers");
    fs::write(&peers_c, format!("a {listen_a} {public_a}\n")).expect("write peers");

    let a = RunningMonitor::start(&[
        path_str(&graph),
        "--identity",
        path_str(&key_a),
        "--listen",
        &listen_a,
        "--peers",
        path_str(&peers_a),
    ]);
    // c knows a's address and real key, but a lists only b.
    let c = RunningMonitor::start(&[
        "--identity",
        path_str(&key_c),
        "--peers",
        path_str(&peers_c),
    ]);
    let (status, list) = c.get("/api/replicas", Some(&c.token));
    assert_eq!(status, 200);
    assert_eq!(text(&list), "[]");
    let (_, machines) = c.get("/api/machines", Some(&c.token));
    let machines = text(&machines);
    assert!(
        machines.contains("does not list this machine's key"),
        "{machines}"
    );
    drop(a);
}

#[test]
fn monitor_refuses_bad_link_setups() {
    let dir = tempfile::tempdir().expect("tempdir");
    let key = dir.path().join("a.key");
    let public = new_key(&key);
    assert_failure_with(&spikke(&["key", "new", path_str(&key)], &[]), "creating");
    let peers = dir.path().join("peers");

    fs::write(&peers, format!("me 127.0.0.1:1 {public}\n")).expect("write peers");
    let args = [
        "monitor",
        "--identity",
        path_str(&key),
        "--peers",
        path_str(&peers),
    ];
    assert_failure_with(&spikke(&args, &[]), "lists this machine's own key");

    fs::write(&peers, "b 127.0.0.1:1 ed25519:00\n").expect("write peers");
    assert_failure_with(&spikke(&args, &[]), "peers: line 1: a public key is");

    let missing = dir.path().join("missing.key");
    let args = ["monitor", "--identity", path_str(&missing)];
    assert_failure_with(&spikke(&args, &[]), "missing.key");
}

#[test]
fn an_edge_takes_two_bytes_for_each_dimension_of_the_space() {
    let dir = tempfile::tempdir().expect("tempdir");
    // (space, nodes, edge record size): version byte, a u16 per dimension, 5 info bytes.
    let spaces = [
        ("30", 30, 8),
        ("5x6", 30, 10),
        ("2x3x5", 30, 12),
        ("2x3x5x2", 60, 14),
        ("2x3x5x2x2", 120, 16),
        ("2x3x5x2x2x2", 240, 18),
        ("2x2x2x2x2x2x2x2x2x2", 1024, 26),
        // A trailing dimension of size 1 isn't a dimension: this is a 5 × 6 sheet.
        ("5x6x1", 30, 10),
    ];
    for (space, nodes, edge_bytes) in spaces {
        let out = dir.path().join(format!("{space}.bin"));
        assert_success_with(&spikke(&[space, "2", path_str(&out)], &[]), "done:");
        let file = fs::read(&out).expect("read graph");
        assert_eq!(
            u32::from_le_bytes(file[36..40].try_into().expect("4 bytes")),
            edge_bytes as u32,
            "{space}: edge record size in the header"
        );
        assert_eq!(
            file.len(),
            HEADER + nodes * NODE_BYTES + nodes * 2 * edge_bytes + nodes * 4,
            "{space}: file length"
        );
        assert_ticks(&file, nodes, 2, 0, space);
        // A tick in place keeps the size and counts every node once.
        assert_success_with(&spikke(&[path_str(&out)], &[]), "done:");
        assert_ticks(&fs::read(&out).expect("read graph"), nodes, 2, 1, space);
    }
}

/// Little-endian `i32` at `at`.
fn i32_at(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

#[test]
fn ticks_of_a_model_give_its_closed_form_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut files: Vec<Vec<u8>> = Vec::new();
    for (tier, options) in [
        ("gpu", &[][..]),
        ("ram", &RAM_TIER[..]),
        ("file", &FILE_TIER[..]),
    ] {
        let g = dir.path().join(format!("{tier}.bin"));
        let mut create = vec![SPACE, "3", path_str(&g), "--model", RING_MODEL];
        create.extend(["--network", "c0ffee"]);
        create.extend(options);
        let output = spikke(&create, &[]);
        assert_success_with(&output, &format!("tier: {tier}"));
        assert_success_with(&output, "2 inbox values per node");
        // Three ticks in one run, then two more: five in all.
        for ticks in ["3", "2"] {
            let mut run = vec![path_str(&g), "--model", RING_MODEL, "--ticks", ticks];
            run.extend(options);
            let output = spikke(&run, &[]);
            assert_overwrote(&output);
            assert_success_with(&output, &format!("{ticks} ticks, now at tick"));
        }
        files.push(fs::read(&g).expect("read"));
    }
    let file = &files[0];
    assert!(files[1] == *file, "ram tier differs from gpu tier");
    assert!(files[2] == *file, "file tier differs from gpu tier");

    assert_eq!(file[80..88], 5u64.to_le_bytes(), "tick count");
    assert_eq!(file[88..92], 2u32.to_le_bytes(), "channels");
    assert_eq!(file.len(), INBOX_OFFSET + SPACE_NODES * 8);
    // Every node has one incoming edge of each index: edges 0 and 2 send 1 and 3 on channel 0,
    // edge 1 sends 2 on channel 1, in every tick; what was sent in tick 0 was read in tick 1.
    for (node, record) in file[HEADER..EDGE_OFFSET]
        .chunks_exact(NODE_BYTES)
        .enumerate()
    {
        assert_eq!(record[0], 0, "version of node {node}");
        let info = &record[1..];
        assert_eq!(i32_at(info, 0), 4, "channel 0 of node {node}");
        assert_eq!(i32_at(info, 4), 2, "channel 1 of node {node}");
        assert_eq!(i32_at(info, 8), 16, "sum of node {node}");
        assert_eq!(i32_at(info, 12), 4, "last tick of node {node}");
    }
    // What was sent in the last tick waits in the file.
    for (node, inbox) in file[INBOX_OFFSET..].chunks_exact(8).enumerate() {
        assert_eq!((i32_at(inbox, 0), i32_at(inbox, 4)), (4, 2), "inbox {node}");
    }
}

/// The version [`KINDS_SETUP`] then [`KINDS_TENFOLD`] give node `node` of a `SPACE` network.
fn kind(node: usize) -> i32 {
    ((node % 7 % 3 + 1) * 10) as i32
}

/// Creates `out` with [`KINDS_MODEL`] and the set-up files `setups`, as a part of network 7.
fn create_kinds(out: &Path, setups: &[&str], options: &[&str]) -> Output {
    let mut args = vec![SPACE, "3", path_str(out), "--model", KINDS_MODEL];
    for setup in setups {
        args.extend(["--setup", setup]);
    }
    args.extend(["--network", "7"]);
    args.extend(options);
    spikke(&args, &[])
}

#[test]
fn set_up_files_set_versions_that_the_model_reads_and_ticks_keep() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut created: Vec<Vec<u8>> = Vec::new();
    let mut ran: Vec<Vec<u8>> = Vec::new();
    for (tier, options) in [
        ("gpu", &[][..]),
        ("ram", &RAM_TIER[..]),
        ("file", &FILE_TIER[..]),
    ] {
        let g = dir.path().join(format!("{tier}.bin"));
        let output = create_kinds(&g, &[KINDS_SETUP, KINDS_TENFOLD], options);
        assert_success_with(&output, &format!("tier: {tier}"));
        assert_success_with(&output, "set-up: ");
        created.push(fs::read(&g).expect("read"));
        // A run needs the model, not the set-up files: they did their work.
        let mut run = vec![path_str(&g), "--model", KINDS_MODEL, "--ticks", "4"];
        run.extend(options);
        assert_overwrote(&spikke(&run, &[]));
        ran.push(fs::read(&g).expect("read"));
    }
    for files in [&created, &ran] {
        assert!(files[1] == files[0], "ram tier differs from gpu tier");
        assert!(files[2] == files[0], "file tier differs from gpu tier");
    }
    let (new, after) = (&created[0], &ran[0]);
    assert_ne!(new[44..52], [0; 8], "the header keeps the set-up hash");
    assert_eq!(new[52..60], [0; 8]);

    let node = |bytes: &[u8], n: usize| bytes[HEADER + n * NODE_BYTES..][..NODE_BYTES].to_vec();
    let edge = |bytes: &[u8], n: usize, i: usize| {
        bytes[EDGE_OFFSET + (n * 3 + i) * EDGE_BYTES..][..EDGE_BYTES].to_vec()
    };
    for n in 0..SPACE_NODES {
        let version = kind(n) as u8;
        // The first set-up file's version (in byte 9 of the info) and its 7, then ten times it.
        let mut record = vec![0u8; NODE_BYTES];
        record[0] = version;
        record[1 + 8] = 7;
        record[1 + 9] = version / 10;
        assert_eq!(node(new, n), record, "new node {n}");
        // Every tick but the first read what the three neurons before sent: synapse `i` of
        // neuron `n - i - 1` sends that neuron's version × (i + 2), plus its version.
        let mut read = 0;
        for i in 0..3 {
            read += kind((n + SPACE_NODES - i - 1) % SPACE_NODES) * (i as i32 + 3);
        }
        record[1..5].copy_from_slice(&(3 * read).to_le_bytes());
        record[1 + 4] = version;
        record[1 + 5] = 4;
        assert_eq!(node(after, n), record, "node {n} after 4 ticks");
        for i in 0..3 {
            let synapse = edge(new, n, i);
            assert_eq!(
                synapse[0],
                i as u8 + 2,
                "version of synapse {i} of node {n}"
            );
            // After the position: info byte 1 is the neuron's version after every set-up file.
            assert_eq!(
                synapse[7..9],
                [0, version],
                "info of synapse {i} of node {n}"
            );
        }
    }
    assert!(
        after[EDGE_OFFSET..INBOX_OFFSET] == new[EDGE_OFFSET..INBOX_OFFSET],
        "ticks changed the synapses"
    );
}

#[test]
fn set_up_files_are_applied_in_the_order_given() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    assert_success_with(
        &create_kinds(&g, &[KINDS_TENFOLD, KINDS_SETUP], &[]),
        "set-up: ",
    );
    let other = dir.path().join("other.bin");
    assert_success_with(
        &create_kinds(&other, &[KINDS_SETUP, KINDS_TENFOLD], &[]),
        "set-up: ",
    );
    let bytes = fs::read(&g).expect("read");
    for n in 0..SPACE_NODES {
        let record = &bytes[HEADER + n * NODE_BYTES..][..NODE_BYTES];
        // Ten times the model's 0, then the other file's version over it.
        assert_eq!(record[0], (n % 7 % 3 + 1) as u8, "version of node {n}");
        assert_eq!(record[1 + 8..1 + 10], [7, 0], "info of node {n}");
    }
    let other = fs::read(&other).expect("read");
    assert_ne!(bytes[44..52], other[44..52], "the hash covers the order");

    // Without a set-up file every version is 0, and the header says there was none.
    let plain = dir.path().join("plain.bin");
    assert_success_with(&create_kinds(&plain, &[], &[]), "nodes created");
    let plain = fs::read(&plain).expect("read");
    assert_eq!(plain[44..52], [0; 8]);
    assert!(
        plain[HEADER..INBOX_OFFSET]
            .chunks_exact(NODE_BYTES)
            .take(SPACE_NODES)
            .all(|record| record[0] == 0),
        "a version without a set-up file"
    );
}

#[test]
fn parts_created_with_the_same_set_up_files_are_the_whole_network() {
    let dir = tempfile::tempdir().expect("tempdir");
    let setups = [KINDS_SETUP, KINDS_TENFOLD];
    let whole = dir.path().join("whole.bin");
    assert_success_with(&create_kinds(&whole, &setups, &[]), "nodes created");
    let mut parts: Vec<String> = Vec::new();
    for k in 0..3 {
        let part = dir.path().join(format!("p{k}.bin"));
        let shard = format!("{k}/3");
        assert_success_with(
            &create_kinds(&part, &setups, &["--shard", &shard]),
            "nodes created",
        );
        parts.push(path_str(&part).to_string());
    }
    let created = fs::read(&whole).expect("read");
    assert!(
        stitch(&parts, 1) == created[HEADER..],
        "new parts differ from the whole"
    );
    let model = ["--model", KINDS_MODEL, "--ticks", "4"];
    assert_overwrote(&spikke(&[&[path_str(&whole)][..], &model].concat(), &[]));
    let mut run: Vec<&str> = parts.iter().map(String::as_str).collect();
    run.extend(model);
    assert_success_with(&spikke(&run, &[]), "4 ticks");
    let after = fs::read(&whole).expect("read");
    assert!(
        stitch(&parts, 1) == after[HEADER..],
        "the parts differ from the whole after 4 ticks"
    );

    // A part made with other set-up files is a part of another network.
    let odd = dir.path().join("odd.bin");
    assert_success_with(
        &create_kinds(&odd, &[KINDS_SETUP], &["--shard", "2/3"]),
        "nodes created",
    );
    let mut mixed: Vec<&str> = vec![&parts[0], &parts[1], path_str(&odd)];
    mixed.extend(model);
    assert_failure_with(&spikke(&mixed, &[]), "set-up files");
}

#[test]
fn refuses_set_up_files_that_set_nothing_up_and_set_up_of_an_existing_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let empty = dir.path().join("empty.wesl");
    fs::write(&empty, "// no functions\n").expect("write");
    assert_failure_with(
        &create_kinds(&g, &[path_str(&empty)], &[]),
        "a set-up file declares",
    );
    let broken = dir.path().join("broken.wesl");
    fs::write(&broken, "fn setupNeuron() -> u32 { return 1u; }\n").expect("write");
    assert_failure_with(&create_kinds(&g, &[path_str(&broken)], &[]), "broken.wesl");
    let missing = dir.path().join("missing.wesl");
    assert_failure_with(
        &create_kinds(&g, &[path_str(&missing)], &[]),
        "reading set-up",
    );
    assert!(!g.exists(), "a refused set-up left a file");

    assert_success_with(&create_kinds(&g, &[KINDS_SETUP], &[]), "nodes created");
    assert_failure_with(
        &spikke(
            &[path_str(&g), "--model", KINDS_MODEL, "--setup", KINDS_SETUP],
            &[],
        ),
        "--setup only applies when creating",
    );
}

#[test]
fn the_built_in_model_runs_the_same_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut files: Vec<Vec<u8>> = Vec::new();
    for (tier, options) in [
        ("gpu", &[][..]),
        ("ram", &RAM_TIER[..]),
        ("file", &FILE_TIER[..]),
    ] {
        let g = dir.path().join(format!("{tier}.bin"));
        let mut create = vec![SPACE, "3", path_str(&g), "--model", "built-in"];
        create.extend(["--network", "5eed"]);
        create.extend(options);
        assert_success_with(&spikke(&create, &[]), "model: built-in");
        let mut run = vec![path_str(&g), "--model", "built-in", "--ticks", "20"];
        run.extend(options);
        assert_success_with(&spikke(&run, &[]), "now at tick 20");
        files.push(fs::read(&g).expect("read"));
    }
    assert!(files[1] == files[0], "ram tier differs from gpu tier");
    assert!(files[2] == files[0], "file tier differs from gpu tier");
    assert!(
        files[0][INBOX_OFFSET..].iter().any(|&b| b != 0),
        "no neuron fired in the last tick"
    );

    // Another network id wires another network.
    let other = dir.path().join("other.bin");
    let create = [SPACE, "3", path_str(&other), "--model", "built-in"];
    assert_success_with(&spikke(&create, &[]), "done:");
    let other = fs::read(&other).expect("read");
    assert!(
        other[EDGE_OFFSET..INBOX_OFFSET] != files[0][EDGE_OFFSET..INBOX_OFFSET],
        "two networks are wired the same"
    );
}

#[test]
fn a_file_runs_only_with_the_model_that_created_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let before = create_graph(&g);

    let output = spikke(&[path_str(&g), "--model", RING_MODEL], &[]);
    assert_failure_with(&output, "was created with the model");
    let output = spikke(&[path_str(&g), "--model", "built-in"], &[]);
    assert_failure_with(&output, "pass its file with --model");
    assert!(fs::read(&g).expect("read") == before, "file changed");
}

#[test]
fn refuses_models_that_cannot_run() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("g.bin");
    let missing = dir.path().join("missing.wesl");
    let output = spikke(
        &["10", "2", path_str(&out), "--model", path_str(&missing)],
        &[],
    );
    assert_failure_with(&output, "reading model");

    let broken = dir.path().join("broken.wesl");
    fs::write(&broken, "const CHANNELS: u32 = 1u;\nfn neuron() {}\n").expect("write");
    let output = spikke(
        &["10", "2", path_str(&out), "--model", path_str(&broken)],
        &[],
    );
    assert_failure_with(&output, "doesn't compile");

    let wide = dir.path().join("wide.wesl");
    let source = fs::read_to_string(STILL_MODEL)
        .expect("read")
        .replace("CHANNELS: u32 = 1u", "CHANNELS: u32 = 17u");
    fs::write(&wide, source).expect("write");
    let output = spikke(
        &["10", "2", path_str(&out), "--model", path_str(&wide)],
        &[],
    );
    assert_failure_with(&output, "CHANNELS is 17");
    assert!(!out.exists(), "a refused run created a file");
}

/// Creates the whole `SPACE` network `id` with `model` and its three parts, in `dir`; returns
/// the path of the whole and the paths of the parts.
fn create_whole_and_parts(dir: &Path, model: &str, id: &str) -> (String, Vec<String>) {
    let whole = path_str(&dir.join(format!("{id}.whole.bin"))).to_string();
    let create = [SPACE, "3", &whole, "--model", model, "--network", id];
    assert_success_with(&spikke(&create, &[]), "done:");
    let mut parts = Vec::new();
    for shard in ["0/3", "1/3", "2/3"] {
        let part = dir.join(format!("{id}.part{}.bin", &shard[..1]));
        let part = path_str(&part).to_string();
        let create = [SPACE, "3", &part, "--model", model, "--network", id];
        let create = [&create[..], &["--shard", shard]].concat();
        assert_success_with(&spikke(&create, &[]), "done:");
        parts.push(part);
    }
    (whole, parts)
}

/// The node, edge and inbox sections of the files `parts` of a `SPACE` network with 3 edges per
/// node and `channels` inbox values, put together as the sections of one file.
fn stitch(parts: &[String], channels: usize) -> Vec<u8> {
    let mut sections = [Vec::new(), Vec::new(), Vec::new()];
    for part in parts {
        let bytes = fs::read(part).expect("read part");
        let count = u64::from_le_bytes(bytes[16..24].try_into().expect("8 bytes")) as usize;
        let edge_offset = HEADER + count * NODE_BYTES;
        let inbox_offset = edge_offset + count * 3 * EDGE_BYTES;
        assert_eq!(bytes.len(), inbox_offset + count * channels * 4);
        sections[0].extend_from_slice(&bytes[HEADER..edge_offset]);
        sections[1].extend_from_slice(&bytes[edge_offset..inbox_offset]);
        sections[2].extend_from_slice(&bytes[inbox_offset..]);
    }
    sections.concat()
}

/// The sections of the files `parts`, whose edges take `edge_bytes` bytes and whose nodes have
/// `edges` edges and one inbox value, put together as the sections of one file.
fn stitch_sections(parts: &[String], edges: usize, edge_bytes: usize) -> Vec<u8> {
    let mut sections = [Vec::new(), Vec::new(), Vec::new()];
    for part in parts {
        let bytes = fs::read(part).expect("read part");
        let count = u64::from_le_bytes(bytes[16..24].try_into().expect("8 bytes")) as usize;
        let edge_offset = HEADER + count * NODE_BYTES;
        let inbox_offset = edge_offset + count * edges * edge_bytes;
        assert_eq!(bytes.len(), inbox_offset + count * 4, "length of {part}");
        sections[0].extend_from_slice(&bytes[HEADER..edge_offset]);
        sections[1].extend_from_slice(&bytes[edge_offset..inbox_offset]);
        sections[2].extend_from_slice(&bytes[inbox_offset..]);
    }
    sections.concat()
}

#[test]
fn a_space_of_seven_dimensions_gives_the_same_bytes_in_every_tier_and_in_parts() {
    // 3 · 2 · 3 · 2 · 3 · 2 · 3 = 648 nodes; an edge is 6 + 2 · 7 = 20 bytes. The built-in model
    // wires at random through the whole space, so every coordinate of a "to" is used.
    const SEVEN: &str = "3x2x3x2x3x2x3";
    const SEVEN_EDGE_BYTES: usize = 20;
    let dir = tempfile::tempdir().expect("tempdir");
    let mut files: Vec<Vec<u8>> = Vec::new();
    for (tier, options) in [
        ("gpu", &[][..]),
        ("ram", &RAM_TIER[..]),
        ("file", &FILE_TIER[..]),
    ] {
        let g = dir.path().join(format!("{tier}.bin"));
        let mut create = vec![SEVEN, "3", path_str(&g), "--network", "7d"];
        create.extend(["--model", "built-in"]);
        create.extend(options);
        let output = spikke(&create, &[]);
        assert_success_with(&output, &format!("tier: {tier}"));
        assert_success_with(&output, "648 nodes (3x2x3x2x3x2x3 space)");
        let mut run = vec![path_str(&g), "--ticks", "6", "--model", "built-in"];
        run.extend(options);
        let output = spikke(&run, &[]);
        assert_success_with(&output, &format!("tier: {tier}"));
        assert_success_with(&output, "now at tick 6");
        files.push(fs::read(&g).expect("read graph"));
    }
    let whole = &files[0];
    assert!(files[1] == *whole, "gpu and ram tier files differ");
    assert!(files[2] == *whole, "gpu and file tier files differ");
    assert_eq!(&whole[40..44], &[7, 0, 0, 0], "dimensions in the header");
    assert_eq!(
        u32::from_le_bytes(whole[36..40].try_into().expect("4 bytes")) as usize,
        SEVEN_EDGE_BYTES
    );
    assert_eq!(
        whole.len(),
        HEADER + 648 * (NODE_BYTES + 3 * SEVEN_EDGE_BYTES + 4)
    );
    // Every edge leads to a point of the space, and the last dimension is used.
    let sizes = [3u16, 2, 3, 2, 3, 2, 3];
    let edges = &whole[HEADER + 648 * NODE_BYTES..][..648 * 3 * SEVEN_EDGE_BYTES];
    let mut last_used = false;
    for (edge, record) in edges.chunks_exact(SEVEN_EDGE_BYTES).enumerate() {
        for (dimension, size) in sizes.iter().enumerate() {
            let at = 1 + 2 * dimension;
            let coordinate = u16::from_le_bytes([record[at], record[at + 1]]);
            assert!(
                coordinate < *size,
                "edge {edge}, dimension {dimension}: {coordinate}"
            );
            last_used |= dimension == 6 && coordinate > 0;
        }
    }
    assert!(
        last_used,
        "no edge leads past the first point of dimension 6"
    );
    assert!(
        whole[HEADER + 648 * (NODE_BYTES + 3 * SEVEN_EDGE_BYTES)..]
            .iter()
            .any(|&b| b != 0),
        "nothing was sent in tick 5"
    );

    // The same network in three parts, run together.
    let mut parts: Vec<String> = Vec::new();
    for shard in ["0/3", "1/3", "2/3"] {
        let part = path_str(&dir.path().join(format!("part{}.bin", &shard[..1]))).to_string();
        let create = [SEVEN, "3", &part, "--network", "7d", "--shard", shard];
        let create = [&create[..], &["--model", "built-in"]].concat();
        assert_success_with(&spikke(&create, &[]), "done:");
        parts.push(part);
    }
    let mut run: Vec<&str> = parts.iter().map(String::as_str).collect();
    run.extend(["--ticks", "6", "--model", "built-in"]);
    let output = spikke(&run, &[]);
    assert_success_with(&output, "done: 3 parts overwritten");
    assert!(
        !text(&output.stdout).contains(" 0 signals between parts"),
        "nothing was exchanged"
    );
    assert!(
        stitch_sections(&parts, 3, SEVEN_EDGE_BYTES) == whole[HEADER..],
        "the parts differ from the whole network"
    );
    let whole_path = path_str(&dir.path().join("gpu.bin")).to_string();
    let of_whole = spikke(&["digest", &whole_path], &[]);
    assert_success_with(&of_whole, "at tick 6: ");
    let mut together: Vec<&str> = vec!["digest"];
    together.extend(parts.iter().map(String::as_str));
    assert_eq!(text(&spikke(&together, &[]).stdout), text(&of_whole.stdout));
}

#[test]
fn a_model_written_for_more_dimensions_runs_in_a_space_of_fewer() {
    // Neuron info 0..4: coordinate 0 + 100 · coordinate 2, through the helpers that read a
    // dimension the space doesn't have as 0. Synapses lead one step along dimension 2, where
    // there is one.
    const MODEL: &str = r#"
import package::structs::{NeuronContext, NeuronInfo, NeuronResult, Signal, SynapseContext, SynapseInfo, SynapseInit};
import package::api::{getCoordinate, getDimensionSize, setCoordinate, setNeuronI32};

const CHANNELS: u32 = 1u;

fn initNeuron(context: NeuronContext) -> NeuronInfo {
    var info: NeuronInfo;
    let value = getCoordinate(context.position, 0u) + 100u * getCoordinate(context.position, 2u);
    setNeuronI32(&info, 0u, i32(value));
    return info;
}

fn initSynapse(context: SynapseContext) -> SynapseInit {
    var info: SynapseInfo;
    var to = context.source;
    setCoordinate(&to, 2u, (getCoordinate(to, 2u) + 1u) % getDimensionSize(2u));
    return SynapseInit(to, info);
}

fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult {
    return NeuronResult(info, 0u);
}

fn synapse(info: SynapseInfo, output: u32, context: SynapseContext) -> Signal {
    return Signal(0u, 0);
}
"#;
    let dir = tempfile::tempdir().expect("tempdir");
    let model = dir.path().join("wide.wesl");
    fs::write(&model, MODEL).expect("write model");
    // (space, nodes, bytes of an edge, the "to" of neuron 5's edge)
    for (space, nodes, edge_bytes, to) in [
        ("4x3", 12usize, 10usize, vec![1u16, 1]),
        ("4x3x2", 24, 12, vec![1, 1, 1]),
    ] {
        let out = dir.path().join(format!("{space}.bin"));
        let create = [space, "1", path_str(&out), "--model", path_str(&model)];
        assert_success_with(&spikke(&create, &[]), "done:");
        let file = fs::read(&out).expect("read graph");
        for node in 0..nodes {
            let expected = (node % 4 + 100 * (node / 12)) as i32;
            let at = HEADER + node * NODE_BYTES + 1;
            assert_eq!(i32_at(&file, at), expected, "{space}: neuron {node}");
        }
        let edge = &file[HEADER + nodes * NODE_BYTES + 5 * edge_bytes..][..edge_bytes];
        let stored: Vec<u16> = edge[1..edge_bytes - 5]
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        assert_eq!(stored, to, "{space}: where neuron 5 leads");
    }
    // Reading the coordinate directly doesn't compile where the space has no such dimension.
    let direct = dir.path().join("direct.wesl");
    let source = MODEL.replace("getCoordinate(context.position, 2u)", "context.position[2]");
    fs::write(&direct, source).expect("write model");
    let out = dir.path().join("refused.bin");
    let create = ["4x3", "1", path_str(&out), "--model", path_str(&direct)];
    assert_failure_with(&spikke(&create, &[]), "Accessing index 2 is out of");
    assert!(!out.exists(), "a refused run created a file");
}

#[test]
fn parts_run_together_give_the_same_bytes_as_the_whole_network() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut digests: Vec<String> = Vec::new();
    for (model, channels, id) in [(RING_MODEL, 2, "a1"), ("built-in", 1, "b2")] {
        let (whole, parts) = create_whole_and_parts(dir.path(), model, id);
        // New parts are the whole network, cut in three.
        let created = fs::read(&whole).expect("read whole");
        assert!(
            stitch(&parts, channels) == created[HEADER..],
            "{id}: new parts"
        );

        let run = [&whole[..], "--model", model, "--ticks", "6"];
        assert_success_with(&spikke(&run, &[]), "now at tick 6");
        // The parts: four ticks on the GPU alone, then two streamed through it in chunks.
        for (ticks, options) in [("4", &[][..]), ("2", &["--gpu-budget", "12000"][..])] {
            let mut run: Vec<&str> = parts.iter().map(String::as_str).collect();
            run.extend(["--model", model, "--ticks", ticks]);
            run.extend(options);
            let output = spikke(&run, &[]);
            assert_success_with(&output, "done: 3 parts overwritten");
            let tier = if options.is_empty() {
                "tier: gpu"
            } else {
                "tier: ram"
            };
            assert_success_with(&output, tier);
            assert!(
                !text(&output.stdout).contains(" 0 signals between parts"),
                "{id}: nothing was exchanged"
            );
        }
        // The digest of the parts is the digest of the whole network, and reading changes
        // neither.
        let before = fs::read(&parts[0]).expect("read part");
        let of_whole = spikke(&["digest", &whole], &[]);
        assert_success_with(
            &of_whole,
            &format!("network 00000000000000{id} at tick 6: "),
        );
        let mut together: Vec<&str> = vec!["digest"];
        together.extend(parts.iter().rev().map(String::as_str));
        let of_parts = spikke(&together, &[]);
        assert_eq!(
            text(&of_parts.stdout),
            text(&of_whole.stdout),
            "{id}: digests"
        );
        assert_eq!(
            text(&of_whole.stdout).trim().len(),
            "network  at tick 6: ".len() + 16 + 64
        );
        assert_failure_with(&spikke(&["digest", &parts[0]], &[]), "missing: part 1, 2");
        assert!(
            fs::read(&parts[0]).expect("read part") == before,
            "digest wrote"
        );
        digests.push(text(&of_whole.stdout));

        let whole_path = whole.clone();
        let whole = fs::read(&whole).expect("read whole");
        assert!(
            stitch(&parts, channels) == whole[HEADER..],
            "{id}: the parts differ from the whole network"
        );
        for part in &parts {
            let bytes = fs::read(part).expect("read part");
            assert_eq!(bytes[80..88], 6u64.to_le_bytes(), "tick count of {part}");
            assert_eq!(bytes[12..16], [0; 4], "status of {part}");
        }
        // One more tick is another state.
        let run = [&whole_path[..], "--model", model];
        assert_success_with(&spikke(&run, &[]), "now at tick 7");
        let later = spikke(&["digest", &whole_path], &[]);
        assert_success_with(&later, "at tick 7: ");
        let (now, then) = (text(&later.stdout), digests.last().expect("a digest"));
        assert_ne!(
            now[now.len() - 65..],
            then[then.len() - 65..],
            "{id}: digest"
        );
    }
}

#[test]
fn a_part_run_alone_loses_what_it_sends_and_falls_out_of_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), RING_MODEL, "c3");

    let output = spikke(&[&parts[0], "--model", RING_MODEL], &[]);
    assert_success_with(&output, "now at tick 1");
    assert!(
        text(&output.stderr).contains("runs alone: what it sends to the other parts is lost"),
        "no warning in:\n{}",
        text(&output.stderr)
    );
    let before: Vec<Vec<u8>> = parts.iter().map(|p| fs::read(p).expect("read")).collect();

    let together: Vec<&str> = parts.iter().map(String::as_str).collect();
    let run = [&together[..], &["--model", RING_MODEL]].concat();
    assert_failure_with(&spikke(&run, &[]), "run together from the same tick");
    let run = [&together[1..], &["--model", RING_MODEL]].concat();
    assert_failure_with(&spikke(&run, &[]), "missing: part 0");
    let run = [&together[1..], &[&parts[1][..], "--model", RING_MODEL]].concat();
    assert_failure_with(&spikke(&run, &[]), "is named twice");
    let copy = path_str(&dir.path().join("copy.bin")).to_string();
    fs::copy(&parts[1], &copy).expect("copy");
    let run = [&together[1..], &[&copy[..], "--model", RING_MODEL]].concat();
    assert_failure_with(&spikke(&run, &[]), "are the same part");
    let run = [&together[1..], &[&whole[..], "--model", RING_MODEL]].concat();
    assert_failure_with(&spikke(&run, &[]), "aren't parts of one network");

    let other = path_str(&dir.path().join("other.bin")).to_string();
    let create = [SPACE, "3", &other, "--model", RING_MODEL, "--shard", "0/3"];
    assert_success_with(&spikke(&create, &[]), "done:");
    let run = [&together[1..], &[&other[..], "--model", RING_MODEL]].concat();
    assert_failure_with(&spikke(&run, &[]), "parts of different networks");

    for (part, before) in parts.iter().zip(&before) {
        assert!(fs::read(part).expect("read") == *before, "{part} changed");
    }
}

/// Starts the binary with `args` and extra environment variables, with its output captured;
/// the caller waits for it.
fn start_spikke(args: &[&str], env: &[(&str, &str)]) -> std::process::Child {
    let mut command = Command::new(env!("CARGO_BIN_EXE_spikke"));
    command.args(args);
    command.env(STATE_DIR, state_dir());
    for (key, value) in env {
        command.env(key, value);
    }
    command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spikke binary starts")
}

/// One replica of a test run: its name, its shard file and its key file.
struct TestReplica {
    name: String,
    file: String,
    key: String,
}

/// A run of replicas of the three shards of a `SPACE` network.
struct TestRun {
    /// The whole network in one file, to compare with.
    whole: String,
    manifest: String,
    model: String,
    replicas: Vec<TestReplica>,
}

impl TestRun {
    /// Creates network `id` with `model`, whole and as three shards, with `groups[k]` replicas
    /// of shard `k` (named `0a`, `0b`, …, each with a copy of the shard file and a key), and
    /// the manifest, to which `settings` is added.
    fn new(dir: &Path, model: &str, id: &str, groups: [usize; 3], settings: &str) -> TestRun {
        let (whole, parts) = create_whole_and_parts(dir, model, id);
        let mut manifest = format!("network {id}\n{settings}\n");
        let mut replicas = Vec::new();
        for (shard, (part, &size)) in parts.iter().zip(&groups).enumerate() {
            for letter in ["a", "b", "c"].iter().take(size) {
                let name = format!("{shard}{letter}");
                let file = path_str(&dir.join(format!("{id}.{name}.bin"))).to_string();
                fs::copy(part, &file).expect("copy the shard");
                let key = path_str(&dir.join(format!("{id}.{name}.key"))).to_string();
                let public = new_key(Path::new(&key));
                manifest.push_str(&format!(
                    "replica {name} {shard} {} {public}\n",
                    free_address()
                ));
                replicas.push(TestReplica { name, file, key });
            }
        }
        let path = path_str(&dir.join(format!("{id}.manifest"))).to_string();
        fs::write(&path, manifest).expect("write the manifest");
        TestRun {
            whole,
            manifest: path,
            model: model.to_string(),
            replicas,
        }
    }

    fn replica(&self, name: &str) -> &TestReplica {
        self.replicas
            .iter()
            .find(|replica| replica.name == name)
            .expect("a replica of the run")
    }

    /// Starts replica `name` for `ticks` ticks.
    fn start(&self, name: &str, ticks: &str, env: &[(&str, &str)]) -> std::process::Child {
        self.start_with(name, ticks, &[], env)
    }

    /// Starts replica `name` for `ticks` ticks with the options `more` besides.
    fn start_with(
        &self,
        name: &str,
        ticks: &str,
        more: &[&str],
        env: &[(&str, &str)],
    ) -> std::process::Child {
        let replica = self.replica(name);
        let mut args = vec![&replica.file[..], "--ticks", ticks];
        args.extend(more);
        args.extend(["--manifest", &self.manifest, "--identity", &replica.key]);
        if self.model != "built-in" {
            args.extend(["--model", &self.model]);
        }
        start_spikke(&args, env)
    }

    /// Runs the whole network in its one file for `ticks` ticks.
    fn run_whole(&self, ticks: u64) {
        let ticks = ticks.to_string();
        let run = [&self.whole[..], "--model", &self.model, "--ticks", &ticks];
        assert_success_with(&spikke(&run, &[]), "done:");
    }

    /// Asserts that every replica's file is its shard of the whole network's file, at tick
    /// `tick`.
    fn assert_equal_to_whole(&self, tick: u64, channels: usize) {
        let whole = fs::read(&self.whole).expect("read whole");
        for letter in ["a", "b", "c"] {
            let files: Vec<String> = (0..3)
                .map(|shard| {
                    let name = format!("{shard}{letter}");
                    let found = self.replicas.iter().find(|replica| replica.name == name);
                    found
                        .unwrap_or(self.replica(&format!("{shard}a")))
                        .file
                        .clone()
                })
                .collect();
            assert!(
                stitch(&files, channels) == whole[HEADER..],
                "replicas '{letter}' differ from the whole network"
            );
            for file in &files {
                let bytes = fs::read(file).expect("read shard");
                assert_eq!(bytes[80..88], tick.to_le_bytes(), "tick count of {file}");
                assert_eq!(bytes[12..16], [0; 4], "status of {file}");
            }
        }
    }
}

/// Waits for every started replica and returns their outputs in the same order. If they take
/// longer than two minutes they are stopped, and the test fails with what they printed: a
/// replica that waits for one that never came up would wait for good.
fn finish(mut children: Vec<std::process::Child>) -> Vec<Output> {
    let started = std::time::Instant::now();
    let mut late = false;
    while !children
        .iter_mut()
        .all(|child| child.try_wait().expect("wait").is_some())
    {
        if started.elapsed().as_secs() > 120 {
            late = true;
            for child in &mut children {
                let _ = child.kill();
            }
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let outputs: Vec<Output> = children
        .into_iter()
        .map(|child| child.wait_with_output().expect("the replica ends"))
        .collect();
    if late {
        let all: Vec<String> = outputs
            .iter()
            .map(|output| {
                let (out, err) = (text(&output.stdout), text(&output.stderr));
                format!("[{}]\n{out}\n{err}", output.status)
            })
            .collect();
        panic!("the replicas didn't end:\n{}", all.join("\n----\n"));
    }
    outputs
}

#[test]
fn shards_in_processes_of_their_own_give_the_same_bytes_as_the_whole_network() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (model, channels, id) in [(RING_MODEL, 2, "d1"), ("built-in", 1, "d2")] {
        let run = TestRun::new(dir.path(), model, id, [1, 1, 1], "");
        let children = ["0a", "1a", "2a"].map(|name| run.start(name, "6", &[]));
        for output in finish(children.into()) {
            assert_success_with(&output, "now at tick 6, 6 tick(s) from tick 0");
            assert_success_with(&output, "quorum 1 of 1 replica(s)");
            assert!(
                !text(&output.stdout).contains(" 0 signals sent"),
                "{id}: nothing was sent in:\n{}",
                text(&output.stdout)
            );
        }
        run.run_whole(6);
        run.assert_equal_to_whole(6, channels);
    }
}

#[test]
fn replicas_that_cannot_reach_each_other_talk_through_a_third() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), RING_MODEL, "d7", [1, 1, 1], "");
    // Nothing gets through between 0a and 1a; 2a reaches both and passes their questions on.
    let children = vec![
        run.start("0a", "6", &[("SPIKKE_TEST_REPLICA_UNREACHABLE", "1a")]),
        run.start("1a", "6", &[("SPIKKE_TEST_REPLICA_UNREACHABLE", "0a")]),
        run.start("2a", "6", &[]),
    ];
    let outputs = finish(children);
    for output in &outputs {
        assert_success_with(output, "now at tick 6, 6 tick(s) from tick 0");
    }
    for cut in &outputs[..2] {
        assert!(
            !text(&cut.stdout).contains(" 0 question(s) asked through other replicas"),
            "a replica that is cut off asked nobody to pass its questions on:\n{}",
            text(&cut.stdout)
        );
        assert_success_with(cut, "and 0 passed on for them");
    }
    assert_success_with(&outputs[2], " 0 question(s) asked through other replicas");
    assert!(
        !text(&outputs[2].stdout).contains("and 0 passed on for them"),
        "the replica in the middle passed nothing on:\n{}",
        text(&outputs[2].stdout)
    );
    // The signals between shards 0 and 1 went through 2a, checked against the votes.
    run.run_whole(6);
    run.assert_equal_to_whole(6, 2);
}

#[test]
fn what_a_run_kept_is_shown_for_a_file_that_was_moved() {
    let dir = tempfile::tempdir().expect("tempdir");
    let graph = dir.path().join("m.bin");
    let create = [SPACE, "3", path_str(&graph), "--network", "c9d1e5"];
    assert_success_with(&spikke(&create, &[]), "done:");
    assert_success_with(
        &spikke(&[path_str(&graph), "--ticks", "2"], &[]),
        "now at tick 2",
    );
    // Moved and renamed: the history is the file's, not the path's.
    let elsewhere = dir.path().join("elsewhere");
    fs::create_dir(&elsewhere).expect("a directory");
    let moved = elsewhere.join("renamed.bin");
    fs::rename(&graph, &moved).expect("moved");

    let monitor = RunningMonitor::start(&[path_str(&moved)]);
    let token = Some(monitor.token.as_str());
    let events = |label: &str| {
        let (status, events) = monitor.get("/api/replicas/renamed.bin/events", token);
        let events = text(&events);
        assert_eq!(status, 200, "{label}: {events}");
        events
    };
    let before = events("after the move");
    assert!(
        before.contains("the run started at tick 0") && before.contains("at tick 2"),
        "the events of the run before the move: {before}"
    );
    // The monitor only read it; the next run of the file takes it up and goes on from it.
    assert_success_with(
        &spikke(&[path_str(&moved), "--ticks", "3"], &[]),
        "now at tick 5",
    );
    let after = events("after the next run");
    assert!(
        after.contains("the run started at tick 0") && after.contains("the run started at tick 2"),
        "the events of both runs: {after}"
    );
    // A copy is another file: it has no history.
    let copy = dir.path().join("copy.bin");
    fs::copy(&moved, &copy).expect("copied");
    let monitor = RunningMonitor::start(&[path_str(&copy)]);
    let token = Some(monitor.token.as_str());
    let (status, none) = monitor.get("/api/replicas/copy.bin/events", token);
    assert_eq!(status, 200, "{}", text(&none));
    assert!(text(&none).contains("\"events\":[]"), "{}", text(&none));
}

#[test]
fn a_question_goes_through_two_replicas_when_one_is_not_enough() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), RING_MODEL, "d8", [2, 1, 1], "");
    // A chain: 0a reaches only 0b, 0b reaches 0a and 1a, 1a reaches 0b and 2a, 2a only 1a. What
    // 0a and 2a ask each other goes through both of the replicas between them.
    const CUT: &str = "SPIKKE_TEST_REPLICA_UNREACHABLE";
    let children = vec![
        run.start("0a", "6", &[(CUT, "1a,2a")]),
        run.start("0b", "6", &[(CUT, "2a")]),
        run.start("1a", "6", &[(CUT, "0a")]),
        run.start("2a", "6", &[(CUT, "0a,0b")]),
    ];
    let outputs = finish(children);
    for output in &outputs {
        assert_success_with(output, "now at tick 6, 6 tick(s) from tick 0");
        assert!(
            !text(&output.stdout).contains(" 0 question(s) asked through other replicas"),
            "a replica of a chain asked nobody to pass its questions on:\n{}",
            text(&output.stdout)
        );
    }
    // The ends of the chain pass nothing on; the two in the middle pass questions on to each
    // other, for the replica behind the other.
    for end in [&outputs[0], &outputs[3]] {
        assert_success_with(end, "and 0 passed on for them");
    }
    for middle in &outputs[1..3] {
        assert!(
            !text(&middle.stdout).contains(", 0 of those to a replica that passed them on"),
            "a replica in the middle passed nothing on to the other:\n{}",
            text(&middle.stdout)
        );
    }
    run.run_whole(6);
    run.assert_equal_to_whole(6, 2);
}

#[test]
fn the_first_result_wins_and_a_slow_replica_takes_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), "built-in", "e1", [2, 1, 1], "");
    let slow = [("SPIKKE_TEST_REPLICA_DELAY_MS", "150")];
    let children = vec![
        run.start("0a", "8", &[]),
        run.start("0b", "8", &slow),
        run.start("1a", "8", &[]),
        run.start("2a", "8", &[]),
    ];
    let outputs = finish(children);
    for output in &outputs {
        assert_success_with(output, "now at tick 8");
    }
    assert_success_with(&outputs[0], " 0 result(s) taken from other replicas");
    assert!(
        !text(&outputs[1].stdout).contains(" 0 result(s) taken"),
        "the slow replica computed everything itself:\n{}",
        text(&outputs[1].stdout)
    );
    run.run_whole(8);
    run.assert_equal_to_whole(8, 1);
}

#[test]
fn a_quorum_outvotes_a_replica_that_lies() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), "built-in", "e2", [3, 1, 1], "shard 0 quorum 2");
    let lies = [("SPIKKE_TEST_REPLICA_LIE_FROM_TICK", "2")];
    // The honest replicas are the slow ones, so the lie is always told before they agree.
    let slow = [("SPIKKE_TEST_REPLICA_DELAY_MS", "300")];
    let children = vec![
        run.start("0a", "6", &slow),
        run.start("0b", "6", &slow),
        run.start("0c", "6", &lies),
        run.start("1a", "6", &[]),
        run.start("2a", "6", &[]),
    ];
    let outputs = finish(children);
    for output in &outputs {
        assert_success_with(output, "now at tick 6");
    }
    assert_success_with(&outputs[0], "quorum 2 of 3 replica(s)");
    let stderr = text(&outputs[2].stderr);
    assert!(
        stderr.contains("result of tick 2 is not the committed one"),
        "the lying replica wasn't told:\n{stderr}"
    );
    assert!(
        !text(&outputs[0].stderr).contains("not the committed one"),
        "an honest replica was outvoted"
    );
    run.run_whole(6);
    run.assert_equal_to_whole(6, 1);
}

#[test]
fn a_replica_with_a_fault_takes_only_the_blocks_that_differ() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), "built-in", "e9", [3, 1, 1], "shard 0 quorum 2");
    let fault = [("SPIKKE_TEST_REPLICA_FAULT_AT_TICK", "2")];
    let slow = [("SPIKKE_TEST_REPLICA_DELAY_MS", "300")];
    let children = vec![
        run.start("0a", "6", &slow),
        run.start("0b", "6", &slow),
        run.start("0c", "6", &fault),
        run.start("1a", "6", &[]),
        run.start("2a", "6", &[]),
    ];
    let outputs = finish(children);
    for output in &outputs {
        assert_success_with(output, "now at tick 6");
    }
    let faulty = &outputs[2];
    assert!(
        text(&faulty.stderr).contains("result of tick 2 is not the committed one"),
        "the replica with the fault wasn't told"
    );
    // One bit of a node record was wrong: the node block came, the inboxes didn't.
    let stdout = text(&faulty.stdout);
    let taken = stdout
        .split("result(s) taken from other replicas (")
        .nth(1)
        .and_then(|rest| rest.split(" over the link)").next())
        .unwrap_or_else(|| panic!("no bytes of taken results in:\n{stdout}"));
    let (came, whole) = taken.split_once(" of their ").expect("two sizes");
    assert_ne!(
        came,
        whole,
        "the whole result came:\n{}",
        text(&faulty.stderr)
    );
    run.run_whole(6);
    run.assert_equal_to_whole(6, 1);
}

#[test]
fn a_tick_without_a_quorum_is_computed_again() {
    let dir = tempfile::tempdir().expect("tempdir");
    let settings = "shard 0 quorum 2\nretries 1";
    let run = TestRun::new(dir.path(), "built-in", "ea", [2, 1, 1], settings);
    // One of two replicas has a fault in tick 2: no two votes agree, until both compute the
    // tick again.
    let fault = [("SPIKKE_TEST_REPLICA_FAULT_AT_TICK", "2")];
    let children = vec![
        run.start("0a", "6", &[]),
        run.start("0b", "6", &fault),
        run.start("1a", "6", &[]),
        run.start("2a", "6", &[]),
    ];
    let outputs = finish(children);
    for output in &outputs {
        assert_success_with(output, "now at tick 6");
    }
    for output in &outputs[..2] {
        let stderr = text(&output.stderr);
        assert!(
            stderr.contains("agrees on tick 2: computing it again (attempt 2 of 2)"),
            "a replica of shard 0 didn't compute the tick again:\n{stderr}"
        );
        assert_success_with(output, " 0 result(s) taken from other replicas");
    }
    run.run_whole(6);
    run.assert_equal_to_whole(6, 1);
}

#[test]
fn without_a_quorum_nothing_is_committed_or_written() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(
        dir.path(),
        "built-in",
        "e3",
        [2, 1, 1],
        "quorum 1\nshard 0 quorum 2",
    );
    let before: Vec<Vec<u8>> = run
        .replicas
        .iter()
        .map(|replica| fs::read(&replica.file).expect("read"))
        .collect();
    let lies = [("SPIKKE_TEST_REPLICA_LIE_FROM_TICK", "1")];
    let children = vec![
        run.start("0a", "5", &[]),
        run.start("0b", "5", &lies),
        run.start("1a", "5", &[]),
        run.start("2a", "5", &[]),
    ];
    for output in finish(children) {
        let stderr = text(&output.stderr);
        assert!(!output.status.success(), "a replica went on:\n{stderr}");
        assert!(
            stderr.contains("tick 1 of shard 0 can't be committed"),
            "no reason in:\n{stderr}"
        );
        assert!(stderr.contains("is at tick 0, as last written"), "{stderr}");
    }
    for (replica, before) in run.replicas.iter().zip(&before) {
        assert!(
            fs::read(&replica.file).expect("read") == *before,
            "{} changed",
            replica.file
        );
    }
}

/// The tick count in the header of the graph file `path`.
fn tick_of(path: &str) -> u64 {
    let bytes = fs::read(path).expect("read");
    u64::from_le_bytes(bytes[80..88].try_into().expect("8 bytes"))
}

#[test]
fn ctrl_c_on_one_replica_stops_all_at_the_same_tick() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), "built-in", "e4", [1, 1, 1], "checkpoint 5");
    let slow = [("SPIKKE_TEST_REPLICA_DELAY_MS", "50")];
    let children: Vec<std::process::Child> = ["0a", "1a", "2a"]
        .iter()
        .map(|name| run.start(name, "100000", &slow))
        .collect();
    // Far enough in for a checkpoint: every 5 ticks, at a tick they all share.
    let started = std::time::Instant::now();
    while tick_of(&run.replica("1a").file) < 5 {
        assert!(
            started.elapsed().as_secs() < 60,
            "no checkpoint was written"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let interrupt = Command::new("kill")
        .args(["-INT", &children[1].id().to_string()])
        .status()
        .expect("kill runs");
    assert!(interrupt.success());
    for output in finish(children) {
        assert_success_with(&output, "(stopped by Ctrl-C on a replica)");
    }
    let tick = tick_of(&run.replica("0a").file);
    assert!((5..100_000).contains(&tick), "stopped at tick {tick}");
    run.run_whole(tick);
    run.assert_equal_to_whole(tick, 1);
}

#[test]
fn sync_repairs_a_file_and_a_late_replica_joins_the_run() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), "built-in", "e5", [2, 1, 1], "");
    let late = run.replica("0b");
    let sync = [
        "sync",
        &late.file,
        "--manifest",
        &run.manifest,
        "--identity",
        &late.key,
    ];
    // Nobody runs yet.
    let slow = [
        ("SPIKKE_TEST_REPLICA_DELAY_MS", "100"),
        ("SPIKKE_TEST_START_GRACE_MS", "0"),
    ];
    let mut children: Vec<std::process::Child> = ["0a", "1a", "2a"]
        .iter()
        .map(|name| run.start(name, "40", &slow))
        .collect();
    // The late replica's file was left "being written" by a run that died: no run takes it.
    let mut broken = fs::read(&late.file).expect("read");
    broken[12..16].copy_from_slice(&1u32.to_le_bytes());
    broken[HEADER..HEADER + 64].fill(0xEE);
    fs::write(&late.file, &broken).expect("write");
    let refused = run.start("0b", "40", &[]).wait_with_output().expect("ends");
    assert_failure_with(&refused, "an earlier run was interrupted");

    let synced = spikke(&sync, &[]);
    assert_success_with(&synced, "as 1 replica(s) of its shard voted");
    let at = tick_of(&late.file);
    assert!((1..40).contains(&at), "synced at tick {at}");
    assert_eq!(
        fs::read(&late.file).expect("read")[12..16],
        [0; 4],
        "status"
    );

    children.push(run.start("0b", "40", &slow));
    let outputs = finish(children);
    for output in &outputs {
        assert_success_with(output, "now at tick 40");
    }
    assert_success_with(
        &outputs[3],
        "joining a run that is under way, until tick 40",
    );
    run.run_whole(40);
    run.assert_equal_to_whole(40, 1);
}

#[test]
fn replicas_of_a_model_that_learns_vote_on_its_synapses_too() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), HEBB_MODEL, "e8", [2, 1, 1], "");
    let late = run.replica("0b");
    let slow = [
        ("SPIKKE_TEST_REPLICA_DELAY_MS", "100"),
        ("SPIKKE_TEST_START_GRACE_MS", "0"),
    ];
    let mut children: Vec<std::process::Child> = ["0a", "1a", "2a"]
        .iter()
        .map(|name| run.start(name, "30", &slow))
        .collect();
    // Everything after the header of the late replica's file is lost: the sync must bring the
    // synapses too, as the run has changed them since.
    let mut broken = fs::read(&late.file).expect("read");
    broken[12..16].copy_from_slice(&1u32.to_le_bytes());
    broken[HEADER..].fill(0xEE);
    fs::write(&late.file, &broken).expect("write");
    let sync = [
        "sync",
        &late.file,
        "--manifest",
        &run.manifest,
        "--identity",
        &late.key,
    ];
    assert_success_with(&spikke(&sync, &[]), "as 1 replica(s) of its shard voted");
    let at = tick_of(&late.file);
    assert!((1..30).contains(&at), "synced at tick {at}");

    // It joins late and takes results, synapses with them, until it has caught up.
    children.push(run.start("0b", "30", &slow));
    for output in &finish(children) {
        assert_success_with(output, "now at tick 30");
    }
    run.run_whole(30);
    run.assert_equal_to_whole(30, 1);
}

#[test]
fn a_replica_that_was_away_computes_the_ticks_it_missed_from_the_log() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(
        dir.path(),
        "built-in",
        "eb",
        [2, 1, 1],
        "log 1000\ncheckpoint 5",
    );
    let slow = [
        ("SPIKKE_TEST_REPLICA_DELAY_MS", "100"),
        ("SPIKKE_TEST_START_GRACE_MS", "0"),
    ];
    let mut children: Vec<std::process::Child> = ["0a", "1a", "2a"]
        .iter()
        .map(|name| run.start(name, "30", &slow))
        .collect();
    // The run is under way without 0b, whose file is still at tick 0: the others have
    // written a checkpoint.
    let first = &run.replica("0a").file;
    let started = std::time::Instant::now();
    while tick_of(first) < 5 {
        assert!(
            started.elapsed().as_secs() < 60,
            "no checkpoint was written"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    children.push(run.start("0b", "30", &[]));
    let outputs = finish(children);
    for output in &outputs {
        assert_success_with(output, "now at tick 30");
    }
    // Every tick it missed it computed, and checked against the votes of the others. (Once it
    // has caught up it may still take a result, as any replica that is slower for a moment.)
    let late = text(&outputs[3].stdout);
    let replayed: u64 = late
        .split(" tick(s) computed from the log")
        .next()
        .and_then(|before| before.rsplit(' ').next())
        .and_then(|count| count.parse().ok())
        .unwrap_or_else(|| panic!("no count of ticks from the log in:\n{late}"));
    assert!(replayed >= 3, "only {replayed} tick(s) came from the log");
    run.run_whole(30);
    run.assert_equal_to_whole(30, 1);
}

/// Replicas whose shard doesn't fit their RAM budget keep it in the file: ticks read and write
/// it chunk by chunk, a result the others ask for is a copy beside it, and a result taken goes
/// straight into it.
#[test]
fn replicas_in_the_file_tier_give_and_take_results() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), HEBB_MODEL, "ec", [2, 1, 1], "checkpoint 5");
    let slow = [
        ("SPIKKE_TEST_REPLICA_DELAY_MS", "100"),
        ("SPIKKE_TEST_START_GRACE_MS", "0"),
    ];
    let mut children = vec![
        run.start_with("0a", "30", &FILE_TIER, &slow),
        run.start("1a", "30", &slow),
        run.start("2a", "30", &slow),
    ];
    // The run is ten ticks in, further than the log reaches back: the late replica takes the
    // whole result, synapses too, from the one in the file tier.
    let first = &run.replica("0a").file;
    let started = std::time::Instant::now();
    while tick_of(first) < 10 {
        assert!(
            started.elapsed().as_secs() < 60,
            "no checkpoint was written"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    children.push(run.start_with("0b", "30", &FILE_TIER, &[]));
    let outputs = finish(children);
    for output in &outputs {
        assert_success_with(output, "now at tick 30");
    }
    for output in [&outputs[0], &outputs[3]] {
        assert_success_with(output, "tier: file");
        assert!(
            text(&output.stderr).contains("tick by tick (the file tier)"),
            "no warning in:\n{}",
            text(&output.stderr)
        );
    }
    let late = text(&outputs[3].stdout);
    assert!(
        !late.contains(" 0 result(s) taken"),
        "the late replica took no result:\n{late}"
    );
    run.run_whole(30);
    run.assert_equal_to_whole(30, 1);
    // No copy of a result is left beside the files.
    let left: Vec<String> = fs::read_dir(dir.path())
        .expect("list")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.contains(".result."))
        .collect();
    assert!(left.is_empty(), "left behind: {left:?}");
}

#[test]
fn a_replica_in_the_file_tier_that_is_outvoted_checks_its_file_against_the_votes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), "built-in", "ed", [3, 1, 1], "shard 0 quorum 2");
    let lies = [("SPIKKE_TEST_REPLICA_LIE_FROM_TICK", "2")];
    let slow = [("SPIKKE_TEST_REPLICA_DELAY_MS", "300")];
    let children = vec![
        run.start("0a", "6", &slow),
        run.start("0b", "6", &slow),
        run.start_with("0c", "6", &FILE_TIER, &lies),
        run.start("1a", "6", &[]),
        run.start("2a", "6", &[]),
    ];
    let outputs = finish(children);
    for output in &outputs {
        assert_success_with(output, "now at tick 6");
    }
    assert_success_with(&outputs[2], "tier: file");
    assert!(
        text(&outputs[2].stderr).contains("result of tick 2 is not the committed one"),
        "the lying replica wasn't told"
    );
    assert!(
        !text(&outputs[2].stdout).contains(" 0 result(s) taken"),
        "the lying replica took no result"
    );
    run.run_whole(6);
    run.assert_equal_to_whole(6, 1);
}

/// A run goes on with another manifest from a tick on: here one that adds a replica to shard 0
/// and asks for both of its replicas to agree.
#[test]
fn the_replicas_of_a_run_change_while_it_runs() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), "built-in", "ee", [2, 1, 1], "checkpoint 5");
    // The run starts with a manifest without 0b.
    let full = fs::read_to_string(&run.manifest).expect("read the manifest");
    let without: Vec<&str> = full
        .lines()
        .filter(|line| !line.starts_with("replica 0b "))
        .collect();
    fs::write(&run.manifest, without.join("\n")).expect("write the manifest");
    let slow = [
        ("SPIKKE_TEST_REPLICA_DELAY_MS", "100"),
        ("SPIKKE_TEST_START_GRACE_MS", "0"),
    ];
    let mut children: Vec<std::process::Child> = ["0a", "1a", "2a"]
        .iter()
        .map(|name| run.start(name, "40", &slow))
        .collect();
    let first = &run.replica("0a").file;
    let started = std::time::Instant::now();
    while tick_of(first) < 5 {
        assert!(
            started.elapsed().as_secs() < 60,
            "no checkpoint was written"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // Every replica of the run is given the next manifest (here they share the file), and the
    // new replica is started with it.
    let next = format!("{}.next", run.manifest);
    fs::write(&next, format!("{full}\nshard 0 quorum 2\nfrom 20\n")).expect("write");
    let joining = run.replica("0b");
    let args = [
        &joining.file[..],
        "--ticks",
        "40",
        "--manifest",
        &next,
        "--identity",
        &joining.key,
    ];
    children.push(start_spikke(&args, &[]));
    let outputs = finish(children);
    for output in &outputs {
        assert_success_with(output, "now at tick 40");
    }
    for output in &outputs[..3] {
        assert_success_with(output, "from tick 20 the run goes on with the manifest");
    }
    assert_success_with(&outputs[3], "quorum 2 of 2 replica(s)");
    assert_success_with(
        &outputs[3],
        "joining a run that is under way, until tick 40",
    );
    run.run_whole(40);
    run.assert_equal_to_whole(40, 1);
}

#[test]
fn a_replica_is_refused_what_is_not_its_shard_or_its_run() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), "built-in", "e6", [1, 1, 1], "");
    let (first, second) = (run.replica("0a"), run.replica("1a"));
    let with = |file: &str, key: &str| {
        spikke(
            &[
                file,
                "--manifest",
                &run.manifest,
                "--identity",
                key,
                "--model",
                "built-in",
            ],
            &[],
        )
    };
    assert_failure_with(&with(&second.file, &first.key), "a replica of shard 0/3");
    assert_failure_with(&with(&run.whole, &first.key), "a replica of shard 0/3");
    let stranger = path_str(&dir.path().join("stranger.key")).to_string();
    new_key(Path::new(&stranger));
    assert_failure_with(
        &with(&first.file, &stranger),
        "lists no replica with the key",
    );
    let other = TestRun::new(dir.path(), "built-in", "e7", [1, 1, 1], "");
    assert_failure_with(
        &with(&other.replica("0a").file, &first.key),
        "is of network",
    );
    let sync = [
        "sync",
        &first.file,
        "--manifest",
        &run.manifest,
        "--identity",
        &first.key,
    ];
    let before = fs::read(&first.file).expect("read");
    assert_failure_with(
        &spikke(&sync, &[("SPIKKE_TEST_GIVE_UP_MS", "300")]),
        "A sync needs a run of the shard's replicas under way",
    );
    assert!(fs::read(&first.file).expect("read") == before, "sync wrote");
}

#[test]
fn the_monitor_shows_a_replica_while_it_runs() {
    let dir = tempfile::tempdir().expect("tempdir");
    // The still model counts a neuron's ticks in its first info byte.
    let run = TestRun::new(dir.path(), STILL_MODEL, "f7", [1, 1, 1], "");
    let file = run.replica("0a").file.clone();
    let before = fs::read(&file).expect("read the shard");
    let nodes = (before.len() - HEADER) / (NODE_BYTES + 3 * EDGE_BYTES + 4);
    let name = "f7.0a.bin";
    let monitor = RunningMonitor::start(&[&file, &run.replica("1a").file]);
    let token = Some(monitor.token.as_str());
    let list = text(&monitor.get("/api/replicas", token).1);
    assert!(list.contains("\"running\":false"), "list: {list}");
    assert!(!list.contains("\"running\":true"), "list: {list}");

    let slow = [("SPIKKE_TEST_REPLICA_DELAY_MS", "150")];
    let children = ["0a", "1a", "2a"].map(|name| run.start(name, "40", &slow));

    // Both monitored files are held by replicas, some ticks into the run.
    let started = std::time::Instant::now();
    let list = loop {
        let list = text(&monitor.get("/api/replicas", token).1);
        let live = list.matches("\"running\":true").count() == 2;
        if live && !list.contains("\"tick\":0,") {
            break list;
        }
        assert!(
            started.elapsed().as_secs() < 60,
            "the replicas never showed as running: {list}"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    assert!(list.contains("\"name\":\"f7.0a.bin\""), "list: {list}");
    assert!(list.contains("\"sizes\":[7,11,13]"), "list: {list}");
    assert!(list.contains("\"tier\":\"gpu\""), "list: {list}");
    assert!(list.contains("\"replica\":\"0a\""), "list: {list}");
    assert!(!list.contains("held by"), "list: {list}");

    let (status, traffic) = monitor.get(&format!("/api/replicas/{name}/traffic"), token);
    let traffic = text(&traffic);
    assert_eq!(status, 200, "traffic: {traffic}");
    assert_eq!(traffic.matches("\"second\":").count(), 30, "{traffic}");
    assert!(traffic.contains("\"name\":\"1a\""), "traffic: {traffic}");
    assert!(traffic.contains("\"name\":\"2a\""), "traffic: {traffic}");
    assert!(!traffic.contains("\"name\":\"0a\""), "traffic: {traffic}");
    // The longer view has whole minutes only, and the run is younger than one.
    let url = format!("/api/replicas/{name}/traffic?history=minutes");
    let (status, history) = monitor.get(&url, token);
    assert_eq!(status, 200, "history: {}", text(&history));
    assert!(
        text(&history).starts_with("{\"minutes\":["),
        "{}",
        text(&history)
    );
    // What happened in the run so far: at least how it started.
    let (status, events) = monitor.get(&format!("/api/replicas/{name}/events?after=0"), token);
    let events = text(&events);
    assert_eq!(status, 200, "events: {events}");
    assert!(events.contains("\"kind\":\"run\""), "events: {events}");
    // It started the run, or joined it: whichever replica was up first.
    assert!(events.contains("until tick 40"), "events: {events}");
    let (_, none) = monitor.get(&format!("/api/replicas/{name}/events?after=100000"), token);
    assert!(text(&none).contains("\"events\":[]"), "{}", text(&none));

    // Records between two ticks: every node has been through the same number of ticks.
    let bytes = format!("/api/replicas/{name}/bytes");
    let (status, neurons) = monitor.get(&format!("{bytes}?section=neurons&first=0&count=3"), token);
    assert_eq!(status, 200, "neurons: {}", text(&neurons));
    assert_eq!(neurons.len(), 3 * NODE_BYTES);
    assert!(neurons[1] > 0, "no tick in the node records");
    assert_eq!(neurons[1], neurons[NODE_BYTES + 1]);
    assert_eq!(neurons[1], neurons[2 * NODE_BYTES + 1]);
    let (status, synapses) =
        monitor.get(&format!("{bytes}?section=synapses&first=7&count=2"), token);
    assert_eq!(status, 200);
    let from = HEADER + nodes * NODE_BYTES + 7 * EDGE_BYTES;
    assert_eq!(synapses, before[from..from + 2 * EDGE_BYTES]);
    let last = nodes - 1;
    let (status, inboxes) = monitor.get(
        &format!("{bytes}?section=inboxes&first={last}&count=5"),
        token,
    );
    assert_eq!(status, 200);
    assert_eq!(inboxes.len(), 4, "one inbox value of the last node");
    // What the neurons returned in the tick before: a u32 each, of the replica's own tick.
    let (status, outputs) = monitor.get(
        &format!("{bytes}?section=outputs&first={}&count=5", last - 1),
        token,
    );
    assert_eq!(status, 200, "outputs: {}", text(&outputs));
    assert_eq!(outputs.len(), 8, "the outputs of the last two nodes");
    let (status, _) = monitor.get(
        &format!("{bytes}?section=neurons&first=0&count=99999999"),
        token,
    );
    assert_eq!(status, 400);

    for output in finish(children.into()) {
        assert_success_with(&output, "now at tick 40");
    }
    let list = text(&monitor.get("/api/replicas", token).1);
    assert!(!list.contains("\"running\":true"), "list: {list}");
    assert!(list.contains("\"tick\":40"), "list: {list}");
    run.run_whole(40);
    run.assert_equal_to_whole(40, 1);
}

/// What node `node` last read on channel 0 with the ring model, from a whole graph file.
fn ring_read(file: &[u8], node: usize) -> i32 {
    let at = HEADER + node * NODE_BYTES + 1;
    i32::from_le_bytes(file[at..at + 4].try_into().expect("4 bytes"))
}

#[test]
fn inputs_are_read_at_their_tick_in_every_tier_and_split() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = dir.path().join("in.txt");
    // Node 5 is in the first shard, node 700 in the last.
    let signals =
        "# tick node channel amount\n0 5 0 100\n2 700 0 -9\n2 700 0 50\n5 5 0 7\n9 5 0 1\n";
    fs::write(&input, signals).expect("write the input");
    let input = path_str(&input);
    let (whole, parts) = create_whole_and_parts(dir.path(), RING_MODEL, "a7");
    let copy = |name: &str| {
        let path = path_str(&dir.path().join(name)).to_string();
        fs::copy(&whole, &path).expect("copy the network");
        path
    };
    let (in_file, in_steps, without, one_tick) = (
        copy("file.bin"),
        copy("steps.bin"),
        copy("without.bin"),
        copy("one.bin"),
    );
    let ring = ["--model", RING_MODEL];

    // After the first tick node 5 has read the input and nothing else: nothing was sent yet.
    let run = [&[&one_tick[..], "--input", input][..], &ring].concat();
    assert_success_with(
        &spikke(&run, &[]),
        "input: 1 signal(s) for the ticks of this run",
    );
    let after_one = fs::read(&one_tick).expect("read");
    assert_eq!(ring_read(&after_one, 5), 100);
    assert_eq!(ring_read(&after_one, 6), 0);

    // Six ticks: the last one reads tick count 5, where every node gets 1 + 3 on channel 0.
    let run = [&[&whole[..], "--ticks", "6", "--input", input][..], &ring].concat();
    assert_success_with(&spikke(&run, &[]), "input: 4 signal(s)");
    let expected = fs::read(&whole).expect("read");
    assert_eq!(ring_read(&expected, 5), 4 + 7);
    assert_eq!(ring_read(&expected, 700), 4);
    // The sum of everything node 700 read on channel 0: five ticks of 4, and the inputs.
    let at = HEADER + 700 * NODE_BYTES + 9;
    let sum = i32::from_le_bytes(expected[at..at + 4].try_into().expect("4 bytes"));
    assert_eq!(sum, 5 * 4 - 9 + 50);

    let run = [
        &[&in_file[..], "--ticks", "6", "--input", input][..],
        &ring,
        &FILE_TIER,
    ]
    .concat();
    assert_success_with(&spikke(&run, &[]), "tier: file");
    assert!(
        fs::read(&in_file).expect("read") == expected,
        "the file tier differs"
    );

    // Stopped and run on: every signal is read once.
    for ticks in ["2", "1", "3"] {
        let run = [
            &[&in_steps[..], "--ticks", ticks, "--input", input][..],
            &ring,
        ]
        .concat();
        assert_success_with(&spikke(&run, &[]), "done:");
    }
    assert!(
        fs::read(&in_steps).expect("read") == expected,
        "three runs differ from one"
    );

    let mut run: Vec<&str> = parts.iter().map(String::as_str).collect();
    run.extend(["--ticks", "6", "--input", input]);
    run.extend(ring);
    assert_success_with(&spikke(&run, &[]), "done:");
    assert!(
        stitch(&parts, 2) == expected[HEADER..],
        "the parts differ from the whole"
    );

    let run = [&[&without[..], "--ticks", "6"][..], &ring].concat();
    assert_success_with(&spikke(&run, &[]), "done:");
    assert!(
        fs::read(&without).expect("read") != expected,
        "the inputs changed nothing"
    );

    // What isn't a signal of this network is refused before anything runs.
    let bad = dir.path().join("bad.txt");
    fs::write(&bad, "0 5 0 1\n0 1001 0 1\n").expect("write");
    let run = [&[&without[..], "--input", path_str(&bad)][..], &ring].concat();
    let before = fs::read(&without).expect("read");
    assert_failure_with(
        &spikke(&run, &[]),
        "line 2: node 1001 is not in a network of 1001",
    );
    assert!(fs::read(&without).expect("read") == before, "file changed");
    assert_failure_with(
        &spikke(&[SPACE, "3", "new.bin", "--input", input], &[]),
        "only apply when ticks of existing files run",
    );
}

#[test]
fn a_recording_holds_the_nodes_after_every_tick() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), RING_MODEL, "a8");
    let in_file = path_str(&dir.path().join("file.bin")).to_string();
    fs::copy(&whole, &in_file).expect("copy the network");
    let record = |name: &str| path_str(&dir.path().join(name)).to_string();
    let (gpu, file, split) = (record("gpu.rec"), record("file.rec"), record("split.rec"));
    let options = |rec: &'static str| -> Vec<&'static str> {
        let mut options = vec!["--ticks", "3", "--model", RING_MODEL];
        options.extend(["--record", rec, "--record-nodes", "330..340"]);
        options
    };
    // Nodes 330..340 lie across the first two of the three parts: the second starts at 333.
    let leak = |text: &String| -> &'static str { Box::leak(text.clone().into_boxed_str()) };
    let (gpu_rec, file_rec, split_rec) = (leak(&gpu), leak(&file), leak(&split));

    let run = [&[&whole[..]][..], &options(gpu_rec)].concat();
    let output = spikke(&run, &[]);
    assert_success_with(&output, "recording nodes 330..340 after every tick");
    assert_success_with(&output, "recorded 3 tick(s)");
    let recording = fs::read(&gpu).expect("read the recording");
    let frame = 10 * NODE_BYTES;
    assert_eq!(recording.len(), 48 + 3 * frame);
    assert_eq!(&recording[0..8], b"spikkrec");
    assert_eq!(recording[24..32], 330u64.to_le_bytes(), "first node");
    assert_eq!(recording[32..40], 10u64.to_le_bytes(), "nodes");
    assert_eq!(
        recording[40..48],
        1u64.to_le_bytes(),
        "tick of the first frame"
    );
    // Frame k is after tick k + 1, which the model wrote as tick k (info bytes 12..16); the
    // last is what the file holds.
    for tick in 0..3 {
        assert_eq!(
            i32_at(&recording[48 + tick * frame + 1..], 12),
            tick as i32,
            "frame {tick}"
        );
    }
    let after = fs::read(&whole).expect("read");
    let nodes = HEADER + 330 * NODE_BYTES..HEADER + 340 * NODE_BYTES;
    assert_eq!(recording[48 + 2 * frame..], after[nodes]);

    let run = [&[&in_file[..]][..], &options(file_rec), &FILE_TIER].concat();
    assert_success_with(&spikke(&run, &[]), "tier: file");
    assert!(
        fs::read(&file).expect("read") == recording,
        "the file tier recorded other bytes"
    );

    let mut run: Vec<&str> = parts.iter().map(String::as_str).collect();
    run.extend(options(split_rec));
    assert_success_with(&spikke(&run, &[]), "recorded 3 tick(s)");
    assert!(
        fs::read(&split).expect("read") == recording,
        "the parts recorded other bytes"
    );

    // A recording is never replaced, and only nodes of the run can be recorded.
    let run = [&[&whole[..]][..], &options(gpu_rec)].concat();
    assert_failure_with(&spikke(&run, &[]), "creating the recording");
    let other = record("other.rec");
    let run = [&parts[2][..], "--model", RING_MODEL, "--record", &other];
    let run = [&run[..], &["--record-nodes", "0..10"]].concat();
    assert_failure_with(&spikke(&run, &[]), "this run holds nodes 667..1001");
    assert_failure_with(
        &spikke(&[&whole, "--record-nodes", "0..10"], &[]),
        "--record-nodes needs --record FILE",
    );
}

/// The outputs of a tick are what the model's `neuron` returned, whatever the tier and however
/// the network is split.
#[test]
fn a_recording_of_outputs_holds_what_the_neurons_returned() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), ECHO_MODEL, "a9");
    let name = |name: &str| path_str(&dir.path().join(name)).to_string();
    let copy = |to: &str| {
        let to = name(to);
        fs::copy(&whole, &to).expect("copy the network");
        to
    };
    let (in_ram, in_file) = (copy("ram.bin"), copy("file.bin"));
    // Nodes 330..340 lie across the first two of the three parts.
    let expected: Vec<u8> = (0..2u32)
        .flat_map(|tick| (330..340u32).map(move |node| 1 + node % 7 + 1000 * tick))
        .flat_map(u32::to_le_bytes)
        .collect();
    let runs: [(&str, Vec<&str>, &[&str]); 4] = [
        ("gpu", vec![&whole], &[]),
        ("ram", vec![&in_ram], &RAM_TIER),
        ("file", vec![&in_file], &FILE_TIER),
        ("split", parts.iter().map(String::as_str).collect(), &[]),
    ];
    for (kind, files, tier) in runs {
        let recording = name(&format!("{kind}.out"));
        let mut run = files.clone();
        run.extend(["--ticks", "2", "--model", ECHO_MODEL, "--record-outputs"]);
        run.extend([&recording[..], "--record-nodes", "330..340"]);
        run.extend(tier);
        let output = spikke(&run, &[]);
        assert_success_with(&output, "recording the outputs of nodes 330..340");
        assert_success_with(&output, "recorded the outputs of 2 tick(s)");
        let bytes = fs::read(&recording).expect("read the recording");
        assert_eq!(&bytes[0..8], b"spikkrec", "{kind}");
        assert_eq!(
            bytes[12..16],
            4u32.to_le_bytes(),
            "{kind}: bytes of a record"
        );
        assert_eq!(bytes[24..32], 330u64.to_le_bytes(), "{kind}: first node");
        assert_eq!(bytes[40..48], 1u64.to_le_bytes(), "{kind}: first frame");
        assert!(bytes[48..] == expected, "{kind}: other outputs");
    }
}

/// Replicas read signals from outside and record like a run of one process: the files are
/// those of the whole network run with the same input, a file never holds an input (a
/// checkpoint is written with the next tick's input already on the GPU), and replicas that
/// read other signals don't start.
#[test]
fn replicas_take_inputs_and_record() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = dir.path().join("in.txt");
    // Node 5 is in the first shard, node 700 in the last. Ticks 2 and 6 are read right after a
    // checkpoint, tick 9 after the run of 6 ticks ended.
    let signals = "0 5 0 100\n2 700 0 -9\n2 5 0 50\n5 5 0 7\n6 700 0 3\n9 5 0 1\n";
    fs::write(&input, signals).expect("write the input");
    let input = path_str(&input);
    let run = TestRun::new(dir.path(), RING_MODEL, "e5", [2, 1, 1], "checkpoint 2");
    let name = |name: &str| path_str(&dir.path().join(name)).to_string();
    let (nodes, outputs, whole_nodes) = (name("1a.rec"), name("1a.out"), name("whole.rec"));
    let feeds = ["--input", input];
    let recording = ["--record", &nodes, "--record-outputs", &outputs];
    let recording = [&feeds[..], &recording, &["--record-nodes", "335..341"]].concat();

    // A replica without the input isn't one of this run: both notice when they meet.
    let odd = vec![
        run.start("1a", "6", &[]),
        run.start_with("2a", "6", &feeds, &[]),
    ];
    for output in finish(odd) {
        assert_failure_with(
            &output,
            "run with other signals from outside: every replica of a run needs the same --input",
        );
    }

    // Shard 1 has one replica, which computes every tick itself: a replica of a larger group may
    // take a tick's result from its group, and that comes without outputs.
    let mut children = vec![run.start_with("1a", "6", &recording, &[])];
    for name in ["0a", "0b", "2a"] {
        children.push(run.start_with(name, "6", &feeds, &[]));
    }
    let done = finish(children);
    for output in &done {
        assert_success_with(output, "now at tick 6");
    }
    assert_success_with(&done[0], "recorded 6 tick(s)");
    assert_success_with(&done[0], "recorded the outputs of 6 tick(s)");
    let whole = [&run.whole[..], "--model", RING_MODEL, "--ticks", "6"];
    let whole = [
        &whole[..],
        &feeds,
        &["--record", &whole_nodes, "--record-nodes", "335..341"],
    ]
    .concat();
    assert_success_with(&spikke(&whole, &[]), "done:");
    run.assert_equal_to_whole(6, 2);
    assert!(
        fs::read(&nodes).expect("read") == fs::read(&whole_nodes).expect("read"),
        "the replica recorded other node records than the whole network"
    );
    let outputs = fs::read(&outputs).expect("read");
    assert_eq!(outputs[40..48], 1u64.to_le_bytes(), "first frame");
    // In the ring model every neuron's output is 1 in every tick.
    let ones: Vec<u8> = [1u32; 36]
        .iter()
        .flat_map(|one| one.to_le_bytes())
        .collect();
    assert!(outputs[48..] == ones, "other outputs");

    // Run on: every signal is read once, whatever the pieces of the run.
    let children = ["0a", "0b", "1a", "2a"].map(|name| run.start_with(name, "4", &feeds, &[]));
    for output in finish(children.into()) {
        assert_success_with(&output, "now at tick 10");
    }
    let whole = [&run.whole[..], "--model", RING_MODEL, "--ticks", "4"];
    assert_success_with(&spikke(&[&whole[..], &feeds].concat(), &[]), "done:");
    run.assert_equal_to_whole(10, 2);
}

/// Parts that don't fit their share of the RAM budget stay in their files while they run
/// together, and give the bytes of the whole network; inputs, recordings and Ctrl-C work as
/// in the other tiers.
#[test]
fn parts_run_together_in_the_file_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), RING_MODEL, "b3");
    let input = dir.path().join("in.txt");
    fs::write(&input, "0 5 0 100\n1 700 1 -9\n3 340 0 7\n").expect("write the input");
    let name = |name: &str| path_str(&dir.path().join(name)).to_string();
    let (rec, out, whole_rec, whole_out) =
        (name("p.rec"), name("p.out"), name("w.rec"), name("w.out"));
    let feeds = |rec: &'static str, out: &'static str| -> Vec<&'static str> {
        let input: &'static str = Box::leak(path_str(&input).to_string().into_boxed_str());
        let mut feeds = vec!["--model", RING_MODEL, "--input", input, "--record", rec];
        feeds.extend(["--record-outputs", out, "--record-nodes", "330..340"]);
        feeds
    };
    let leak = |text: &String| -> &'static str { Box::leak(text.clone().into_boxed_str()) };

    // A Ctrl-C in the second tick (each part is 42 chunks of 8 nodes: step 130 is in tick 2)
    // ends the run with that tick, and every part is whole.
    let mut run: Vec<&str> = parts.iter().map(String::as_str).collect();
    run.extend(["--ticks", "5"]);
    run.extend(feeds(leak(&rec), leak(&out)));
    run.extend(FILE_TIER);
    let output = spikke(&run, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", "130")]);
    assert_success_with(&output, "tier: file");
    assert_success_with(&output, "stopped by Ctrl-C after 2 of 5 ticks");
    assert!(
        text(&output.stderr).contains("now being overwritten, tick by tick"),
        "no warning in:\n{}",
        text(&output.stderr)
    );
    let run_whole = |ticks: &'static str, more: &[&'static str]| {
        let run = [&[&whole[..], "--ticks", ticks][..], more].concat();
        assert_success_with(&spikke(&run, &[]), "done:");
    };
    run_whole("2", &feeds(leak(&whole_rec), leak(&whole_out)));
    let whole_bytes = fs::read(&whole).expect("read whole");
    assert!(
        stitch(&parts, 2) == whole_bytes[HEADER..],
        "the parts differ from the whole network after 2 ticks"
    );
    for (ours, theirs) in [(&rec, &whole_rec), (&out, &whole_out)] {
        assert!(
            fs::read(ours).expect("read") == fs::read(theirs).expect("read"),
            "{ours} differs from the whole network's recording"
        );
    }

    // Run on to tick 5: the input of tick 3 is read once.
    let input = leak(&path_str(&input).to_string());
    let more = ["--model", RING_MODEL, "--input", input];
    let mut run: Vec<&str> = parts.iter().map(String::as_str).collect();
    run.extend(["--ticks", "3"]);
    run.extend(more);
    run.extend(FILE_TIER);
    assert_success_with(&spikke(&run, &[]), "now at tick 5");
    run_whole("3", &more);
    let whole_bytes = fs::read(&whole).expect("read whole");
    assert!(
        stitch(&parts, 2) == whole_bytes[HEADER..],
        "the parts differ from the whole network after 5 ticks"
    );
    for part in &parts {
        assert_eq!(
            fs::read(part).expect("read")[12..16],
            [0; 4],
            "status of {part}"
        );
    }

    // A forced quit inside a tick leaves the parts marked, and they are refused.
    let mut run: Vec<&str> = parts.iter().map(String::as_str).collect();
    run.extend(["--model", RING_MODEL]);
    run.extend(FILE_TIER);
    let output = spikke(&run, &[("SPIKKE_TEST_QUIT_AFTER_CHUNKS", "50")]);
    assert_eq!(output.status.code(), Some(130));
    for part in &parts {
        assert!(
            text(&output.stderr).contains(&format!("interrupted: {part} is corrupted")),
            "{part} not reported in:\n{}",
            text(&output.stderr)
        );
    }
    assert_failure_with(&spikke(&run, &[]), "interrupted");
}

/// A run of one process answers the monitor while it holds its files: where it is, and its
/// records and outputs between two ticks.
#[test]
fn the_monitor_shows_a_run_of_one_process() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), ECHO_MODEL, "b7");
    let before = fs::read(&whole).expect("read the network");
    let mut files = vec![&whole[..]];
    files.extend(parts.iter().map(String::as_str));
    let monitor = RunningMonitor::start(&files);
    let token = Some(monitor.token.as_str());
    let wait_for = |running: usize| -> String {
        let started = std::time::Instant::now();
        loop {
            let list = text(&monitor.get("/api/replicas", token).1);
            let live = list.matches("\"state\":\"computing\"").count() == running;
            if live && list.matches("\"running\":true").count() == running {
                return list;
            }
            assert!(
                started.elapsed().as_secs() < 60,
                "never {running} running: {list}"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    };
    let u32_at = |bytes: &[u8], at: usize| {
        u32::from_le_bytes(bytes[at * 4..at * 4 + 4].try_into().expect("4 bytes"))
    };

    // One file, about ten seconds of ticks.
    let run = start_spikke(&[&whole, "--model", ECHO_MODEL, "--ticks", "8000"], &[]);
    let list = wait_for(1);
    assert!(list.contains("\"tier\":\"gpu\""), "list: {list}");
    assert!(list.contains("\"end\":8000"), "list: {list}");
    let bytes = "/api/replicas/b7.whole.bin/bytes";
    let (status, neurons) = monitor.get(&format!("{bytes}?section=neurons&first=0&count=3"), token);
    assert_eq!(status, 200, "neurons: {}", text(&neurons));
    assert_eq!(neurons[0], neurons[NODE_BYTES], "records of two ticks");
    assert_eq!(neurons[0], neurons[2 * NODE_BYTES], "records of two ticks");
    let (status, synapses) =
        monitor.get(&format!("{bytes}?section=synapses&first=7&count=2"), token);
    assert_eq!(status, 200);
    let from = EDGE_OFFSET + 7 * EDGE_BYTES;
    assert_eq!(synapses, before[from..from + 2 * EDGE_BYTES]);
    // An output of the echo model is 1 + coordinate 0 + 1000 · tick: nodes 0, 1 and 2 of one
    // tick.
    let started = std::time::Instant::now();
    let outputs = loop {
        let (status, outputs) =
            monitor.get(&format!("{bytes}?section=outputs&first=0&count=3"), token);
        if status == 200 {
            break outputs;
        }
        assert_eq!(status, 404, "outputs: {}", text(&outputs));
        assert!(started.elapsed().as_secs() < 30, "never an output");
    };
    let first = u32_at(&outputs, 0);
    assert_eq!((first - 1) % 1000, 0, "node 0 is at coordinate 0");
    assert_eq!(u32_at(&outputs, 1), first + 1);
    assert_eq!(u32_at(&outputs, 2), first + 2);
    let (status, traffic) = monitor.get("/api/replicas/b7.whole.bin/traffic", token);
    assert_eq!(status, 200, "traffic: {}", text(&traffic));
    let (status, events) = monitor.get("/api/replicas/b7.whole.bin/events", token);
    let events = text(&events);
    assert_eq!(status, 200, "events: {events}");
    assert!(
        events.contains("the run started at tick"),
        "events: {events}"
    );
    assert_success_with(&finish(vec![run]).remove(0), "now at tick 8000");
    let list = text(&monitor.get("/api/replicas", token).1);
    assert!(!list.contains("\"running\":true"), "list: {list}");
    assert!(list.contains("\"tick\":8000"), "list: {list}");
    // The run is over: what it kept is still shown, and a request that waits for more comes
    // back empty when its wait is over.
    let (_, events) = monitor.get("/api/replicas/b7.whole.bin/events", token);
    let events = text(&events);
    assert!(events.contains("the run started at tick"), "kept: {events}");
    assert!(
        events.contains("writing the file at tick 8000"),
        "kept: {events}"
    );
    let waited = std::time::Instant::now();
    let url = "/api/replicas/b7.whole.bin/events?after=100000&wait=1";
    let (status, none) = monitor.get(url, token);
    assert_eq!(status, 200, "{}", text(&none));
    assert!(text(&none).contains("\"events\":[]"), "{}", text(&none));
    assert!(waited.elapsed().as_millis() >= 900, "it didn't wait");

    // The parts of a network run together: each answers for its own file.
    let mut args: Vec<&str> = parts.iter().map(String::as_str).collect();
    args.extend(["--model", ECHO_MODEL, "--ticks", "4000"]);
    let run = start_spikke(&args, &[]);
    let list = wait_for(3);
    assert!(list.contains("\"shardCount\":3"), "list: {list}");
    let bytes = "/api/replicas/b7.part1.bin/bytes";
    let (status, neurons) = monitor.get(&format!("{bytes}?section=neurons&first=0&count=2"), token);
    assert_eq!(status, 200, "neurons: {}", text(&neurons));
    assert_eq!(neurons[0], neurons[NODE_BYTES], "records of two ticks");
    assert_success_with(&finish(vec![run]).remove(0), "now at tick 4000");
}

/// A model with a `learn` function changes its synapses in every tick, and every tier and the
/// parts of a network run together give the same bytes, synapses included.
#[test]
fn a_model_that_learns_changes_its_synapses_the_same_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), HEBB_MODEL, "c4");
    let copy = |name: &str| {
        let path = path_str(&dir.path().join(name)).to_string();
        fs::copy(&whole, &path).expect("copy the network");
        path
    };
    let (in_ram, in_file, in_steps) = (copy("ram.bin"), copy("file.bin"), copy("steps.bin"));
    let before = fs::read(&whole).expect("read");
    let hebb = ["--model", HEBB_MODEL, "--ticks", "5"];
    assert_success_with(
        &spikke(&[&[&whole[..]][..], &hebb].concat(), &[]),
        "tier: gpu",
    );
    let after = fs::read(&whole).expect("read");
    assert!(
        after[..80] == before[..80] && after[88..HEADER] == before[88..HEADER],
        "the header's shape changed"
    );

    // Synapse `i` of a neuron starts with weight `i + 1` and gains one in every tick its neuron
    // fires in: node 0 (coordinate 0) in ticks 0, 2 and 4, node 1 in ticks 1 and 3.
    let synapse = |bytes: &[u8], node: usize, i: usize| -> [u8; 3] {
        let at = EDGE_OFFSET + (node * 3 + i) * EDGE_BYTES;
        // The version byte, then after the 3 coordinates the weight and the tick learned in.
        [bytes[at], bytes[at + 7], bytes[at + 8]]
    };
    assert_eq!(synapse(&before, 0, 0), [0, 1, 0]);
    assert_eq!(synapse(&after, 0, 0), [0, 4, 4]);
    assert_eq!(synapse(&after, 0, 2), [0, 6, 4]);
    assert_eq!(synapse(&after, 1, 1), [0, 4, 3]);
    // Neuron 3 reads what neurons 2, 1 and 0 sent it through their synapses 0, 1 and 2, with
    // the weights they had before each tick: 1, 2, 3 at first.
    let read = |bytes: &[u8], node: usize| -> i32 {
        let at = HEADER + node * NODE_BYTES + 1;
        i32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
    };
    // Sent in ticks 0..4 and read by the end of tick 4: neurons 0 and 2 fire in ticks 0 and 2
    // (weights 3, 4 and 1, 2), neuron 1 in ticks 1 and 3 (weights 2, 3).
    assert_eq!(read(&after, 3), (3 + 4) + (1 + 2) + (2 + 3));

    for (tier, file, options) in [
        ("ram", &in_ram, &RAM_TIER[..]),
        ("file", &in_file, &FILE_TIER),
    ] {
        let run = [&[&file[..]][..], &hebb, options].concat();
        assert_success_with(&spikke(&run, &[]), &format!("tier: {tier}"));
        assert!(
            fs::read(file).expect("read") == after,
            "the {tier} tier differs"
        );
    }
    // In pieces: 2 ticks, then 3.
    for ticks in ["2", "3"] {
        let run = [&in_steps[..], "--model", HEBB_MODEL, "--ticks", ticks];
        assert_success_with(&spikke(&run, &[]), "done:");
    }
    assert!(
        fs::read(&in_steps).expect("read") == after,
        "a run in pieces differs"
    );
    // The parts together, in RAM and in their files.
    let part_copies: Vec<String> = parts
        .iter()
        .map(|part| {
            let to = format!("{part}.copy");
            fs::copy(part, &to).expect("copy the part");
            to
        })
        .collect();
    for (files, options) in [(&parts, &[][..]), (&part_copies, &FILE_TIER[..])] {
        let mut run: Vec<&str> = files.iter().map(String::as_str).collect();
        run.extend(hebb);
        run.extend(options);
        assert_success_with(&spikke(&run, &[]), "now at tick 5");
        assert!(
            stitch(files, 1) == after[HEADER..],
            "the parts differ from the whole network"
        );
    }
}
