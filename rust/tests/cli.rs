//! End-to-end tests of the `spikke` binary. They need a GPU adapter.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

/// Runs the binary with `args` and extra environment variables, capturing its output.
fn spikke(args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_spikke"));
    command.args(args);
    for (key, value) in env {
        command.env(key, value);
    }
    command.output().expect("spikke binary runs")
}

/// Bytes of a node record: a version byte, then 16 info bytes.
const NODE_BYTES: usize = 17;
/// Bytes of an edge record: a version byte, the target's position (5 × u16), then 5 info bytes.
const EDGE_BYTES: usize = 16;
/// The space most tests use: 7 × 11 × 13 = 1001 nodes.
const SPACE: &str = "7x11x13";
const SPACE_NODES: usize = 1001;
/// Offset of the edge section of a `SPACE` graph file.
/// Size of the file header.
const HEADER: usize = 80;
const EDGE_OFFSET: usize = HEADER + NODE_BYTES * SPACE_NODES;
/// Length of a `SPACE` graph file with 3 edges per node.
const SPACE_FILE_LEN: usize = EDGE_OFFSET + SPACE_NODES * 3 * EDGE_BYTES;

/// Version byte of node `node`, read from a whole graph file.
fn node_version(file: &[u8], node: usize) -> u8 {
    file[HEADER + NODE_BYTES * node]
}

/// Asserts that every node and edge record of a graph file of `nodes` nodes and
/// `edges_per_node` edges per node has version `version` and zeros elsewhere, as after `version`
/// runs over a new file.
fn assert_versions(file: &[u8], nodes: usize, edges_per_node: usize, version: u8, label: &str) {
    let edge_offset = HEADER + NODE_BYTES * nodes;
    assert_eq!(
        file.len(),
        edge_offset + nodes * edges_per_node * EDGE_BYTES,
        "{label}: file length"
    );
    for (node, record) in file[HEADER..edge_offset]
        .chunks_exact(NODE_BYTES)
        .enumerate()
    {
        assert_eq!(record[0], version, "{label}: version of node {node}");
        assert!(
            record[1..].iter().all(|&b| b == 0),
            "{label}: info of node {node}"
        );
    }
    for (edge, record) in file[edge_offset..].chunks_exact(EDGE_BYTES).enumerate() {
        assert_eq!(record[0], version, "{label}: version of edge {edge}");
        assert!(
            record[1..].iter().all(|&b| b == 0),
            "{label}: to and info of edge {edge}"
        );
    }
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

const FILE_TIER: [&str; 4] = ["--gpu-budget", "4K", "--ram-budget", "16K"];

#[test]
fn all_tiers_write_identical_files() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = dir.path().join("a.bin");
    let b = dir.path().join("b.bin");
    let c = dir.path().join("c.bin");

    let output = spikke(&[SPACE, "3", path_str(&a)], &[]);
    assert_success_with(&output, "tier: gpu");
    assert_success_with(&output, "1001 nodes (7x11x13 space) × 3 edges per node");
    let output = spikke(&[SPACE, "3", path_str(&b), "--gpu-budget", "4K"], &[]);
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
    let without_id = |bytes: &[u8]| [&bytes[..72], &bytes[HEADER..]].concat();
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
    assert_success_with(&output, "nodes processed (GPU time ");
    assert_versions(&bytes_a, SPACE_NODES, 3, 1, "new file");
}

#[test]
fn five_dimensional_space_in_ram_and_file_tiers() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut files = Vec::new();
    for (name, options) in [
        ("r.bin", &["--gpu-budget", "4K"][..]),
        ("f.bin", &FILE_TIER),
    ] {
        let out = dir.path().join(name);
        let mut args = vec!["2x3x5x7x11", "2", path_str(&out), "--network", "7"];
        args.extend(options);
        assert_success_with(&spikke(&args, &[]), "2310 nodes (2x3x5x7x11 space)");
        files.push(fs::read(&out).expect("read"));
    }
    assert!(files[0] == files[1], "ram and file tier files differ");
    assert_eq!(
        &files[0][40..60],
        &[2, 0, 0, 0, 3, 0, 0, 0, 5, 0, 0, 0, 7, 0, 0, 0, 11, 0, 0, 0]
    );
    assert_versions(&files[0], 2310, 2, 1, "5-D file");
}

#[test]
fn refuses_bad_space() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("g.bin");
    for (space, expected) in [
        ("7x0", "outside 1..=65536"),
        ("70000", "outside 1..=65536"),
        ("1x2x3x4x5x6", "1 to 5 dimensions"),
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
    assert_versions(&bytes, SPACE_NODES, 3, 3, "after two runs in place");
    assert_eq!(bytes[12..16], [0, 0, 0, 0], "status must be complete");
}

/// Pattern for byte `k` of the node and edge sections; it takes every value, 255 included (a
/// version that wraps to 0).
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

/// Asserts that one run over a [`fill_with_pattern`] file incremented the version of every node
/// and edge and kept every other byte (info and edge targets).
fn assert_pattern_processed_once(bytes: &[u8], label: &str) {
    assert_eq!(
        bytes[12..16],
        [0, 0, 0, 0],
        "{label}: status must be complete"
    );
    let mut expected: Vec<u8> = (0..bytes.len() - HEADER).map(pattern_byte).collect();
    let (nodes, edges) = expected.split_at_mut(EDGE_OFFSET - HEADER);
    for record in nodes.chunks_exact_mut(NODE_BYTES) {
        record[0] = record[0].wrapping_add(1);
    }
    for record in edges.chunks_exact_mut(EDGE_BYTES) {
        record[0] = record[0].wrapping_add(1);
    }
    for (k, (&got, &want)) in bytes[HEADER..].iter().zip(&expected).enumerate() {
        assert_eq!(got, want, "{label}: byte {k} of the sections");
    }
}

#[test]
fn processing_in_place_counts_versions_and_keeps_data_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let mut pattern = create_graph(&g);
    fill_with_pattern(&mut pattern);

    let tiers: [(&str, &[&str]); 5] = [
        ("tier: gpu", &[]),
        ("tier: ram", &["--gpu-budget", "4K"]),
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
fn interrupt_during_overwrite_marks_file_corrupted() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    create_graph(&g);
    let mut args = vec![path_str(&g)];
    args.extend(FILE_TIER);

    let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", "3")]);
    assert_failure_with(&output, "is corrupted (3 of 17 chunks done)");
    let bytes = fs::read(&g).expect("read");
    assert_eq!(bytes[12], 1, "status must stay 1");
    // Chunks hold 60 nodes: the first three were processed again, the rest not.
    for (node, runs) in [(0, 2), (179, 2), (180, 1), (1000, 1)] {
        assert_eq!(node_version(&bytes, node), runs, "version of node {node}");
    }

    assert_failure_with(
        &spikke(&[path_str(&g)], &[]),
        "interrupted while writing this file",
    );
}

#[test]
fn interrupt_before_overwrite_leaves_file_unchanged() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let before = create_graph(&g);

    let output = spikke(
        &[path_str(&g), "--gpu-budget", "4K"],
        &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", "1")],
    );
    assert_failure_with(&output, "unchanged");
    assert!(text(&output.stdout).contains("tier: ram"));
    assert!(fs::read(&g).expect("read") == before, "file changed");
}

const RAM_TIER: [&str; 2] = ["--gpu-budget", "4K"];

/// Asserts that `bytes` is a complete `SPACE` graph with 3 edges per node whose nodes have all
/// been processed `runs` times.
fn assert_complete_after_runs(bytes: &[u8], runs: u8) {
    assert_eq!(bytes[12..16], [0, 0, 0, 0], "status must be complete");
    assert_versions(bytes, SPACE_NODES, 3, runs, "complete file");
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
        assert_complete_after_runs(&fs::read(&out).expect("read"), 1);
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
        assert_complete_after_runs(&fs::read(&g).expect("read"), 2);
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
    // Chunks hold 60 nodes: the first two are written with the new version, the rest not.
    for (node, runs) in [(0, 2), (119, 2), (120, 1), (1000, 1)] {
        assert_eq!(node_version(&bytes, node), runs, "version of node {node}");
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
    assert_eq!(neuron[0], 2, "the monitor reads what the run wrote");
}

#[test]
fn monitor_refuses_a_port_in_use() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
    let port = listener.local_addr().expect("address").port().to_string();
    let output = spikke(&["monitor", "--port", &port], &[]);
    assert_failure_with(&output, &format!("listening on 127.0.0.1:{port}"));
}

/// A loopback address nothing listens on right now.
fn free_address() -> String {
    let socket = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    socket.local_addr().expect("address").to_string()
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
            bytes[40..60],
            whole[40..60],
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
        edges.extend_from_slice(&bytes[edge_offset..]);
    }
    // Together the parts are the whole network, one run ahead of the whole file.
    let stitched = [&whole[..HEADER], &nodes[..], &edges[..]].concat();
    assert_eq!(
        stitched.len(),
        whole.len(),
        "the parts cover the space exactly"
    );
    assert_versions(&stitched, SPACE_NODES, 3, 2, "stitched parts");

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
