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

/// Word `word` (0..3) of node `node`'s record, read little-endian from a whole graph file.
fn node_word(file: &[u8], node: u64, word: u64) -> u32 {
    let at = (64 + 12 * node + 4 * word) as usize;
    u32::from_le_bytes(file[at..at + 4].try_into().expect("4-byte slice"))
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

    let output = spikke(&["1001", "3", path_str(&a)], &[]);
    assert_success_with(&output, "tier: gpu");
    let output = spikke(&["1001", "3", path_str(&b), "--gpu-budget", "4K"], &[]);
    assert_success_with(&output, "tier: ram");
    let mut args = vec!["1001", "3", path_str(&c)];
    args.extend(FILE_TIER);
    let output = spikke(&args, &[]);
    assert_success_with(&output, "tier: file");

    let bytes_a = fs::read(&a).expect("read a");
    let bytes_b = fs::read(&b).expect("read b");
    let bytes_c = fs::read(&c).expect("read c");
    assert_eq!(bytes_a.len(), 64 + 54_054);
    assert!(bytes_a == bytes_b, "gpu and ram tier files differ");
    assert!(bytes_a == bytes_c, "gpu and file tier files differ");
    assert_eq!(bytes_a[12..16], [0, 0, 0, 0], "status must be complete");
    assert_success_with(&output, "nodes processed (GPU time ");
    assert_eq!(node_word(&bytes_a, 1000, 0), 1000);
    assert_eq!(node_word(&bytes_a, 1000, 1), 1);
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
    assert_success_with(&spikke(&["1001", "3", path_str(&a)], &[]), "done:");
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

    let output = spikke(&["1001", "3", path_str(&out)], &[]);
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
    let mut args = vec!["1001", "3", path_str(&out)];
    args.extend(FILE_TIER);

    let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", "3")]);
    assert_failure_with(&output, "was not created");
    assert!(!out.exists(), "interrupted file was left behind");
}

/// Creates a 1001 × 3 graph at `path` (GPU tier) and returns its bytes.
fn create_graph(path: &Path) -> Vec<u8> {
    assert_success_with(&spikke(&["1001", "3", path_str(path)], &[]), "done:");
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
    for node in [0, 500, 1000] {
        assert_eq!(
            node_word(&bytes, node, 0),
            node as u32,
            "index of node {node}"
        );
        assert_eq!(node_word(&bytes, node, 1), 3, "run count of node {node}");
    }
    assert_eq!(bytes[12..16], [0, 0, 0, 0], "status must be complete");
}

/// Pattern for word 1 (the run counter) of node `node` before a run.
fn pattern_word1(node: u64) -> u32 {
    (node as u32).wrapping_mul(3).wrapping_add(100)
}

/// Pattern for word 2 (not touched by the shader) of node `node`.
fn pattern_word2(node: u64) -> u32 {
    (node as u32).wrapping_mul(2_654_435_761) ^ 0xA5A5_5A5A
}

/// Pattern for byte `k` of the edge section.
fn pattern_edge_byte(k: usize) -> u8 {
    (k.wrapping_mul(31).wrapping_add(7) % 251) as u8
}

/// Rewrites node words 1 and 2 and every edge byte of a 1001 × 3 graph file with non-zero
/// patterns, so a run that drops or misplaces any of them is caught.
fn fill_with_pattern(bytes: &mut [u8]) {
    let edge_offset = 64 + 12 * 1001;
    for node in 0..1001u64 {
        let at = (64 + 12 * node) as usize;
        bytes[at + 4..at + 8].copy_from_slice(&pattern_word1(node).to_le_bytes());
        bytes[at + 8..at + 12].copy_from_slice(&pattern_word2(node).to_le_bytes());
    }
    for (k, byte) in bytes[edge_offset..].iter_mut().enumerate() {
        *byte = pattern_edge_byte(k);
    }
}

/// Asserts that one run over a [`fill_with_pattern`] file stamped word 0, incremented word 1 and
/// kept word 2 and every edge byte.
fn assert_pattern_processed_once(bytes: &[u8], label: &str) {
    assert_eq!(
        bytes[12..16],
        [0, 0, 0, 0],
        "{label}: status must be complete"
    );
    for node in 0..1001u64 {
        assert_eq!(
            node_word(bytes, node, 0),
            node as u32,
            "{label}: index of {node}"
        );
        assert_eq!(
            node_word(bytes, node, 1),
            pattern_word1(node) + 1,
            "{label}: run count of node {node}"
        );
        assert_eq!(
            node_word(bytes, node, 2),
            pattern_word2(node),
            "{label}: word 2 of node {node}"
        );
    }
    let edge_offset = 64 + 12 * 1001;
    for (k, &byte) in bytes[edge_offset..].iter().enumerate() {
        assert_eq!(byte, pattern_edge_byte(k), "{label}: edge byte {k}");
    }
}

#[test]
fn processing_in_place_keeps_edges_and_word_2_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let mut pattern = create_graph(&g);
    fill_with_pattern(&mut pattern);

    let tiers: [(&str, &[&str]); 5] = [
        ("tier: gpu", &[]),
        ("tier: ram", &["--gpu-budget", "4K"]),
        ("tier: file", &FILE_TIER),
        // One node per chunk: every chunk's 42 edge bytes are padded on upload.
        ("tier: ram", &["--gpu-budget", "54"]),
        ("tier: file", &["--gpu-budget", "54", "--ram-budget", "1K"]),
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

    let damaged: [(&str, Vec<u8>); 3] = [
        ("truncated or damaged", good[..good.len() - 1].to_vec()),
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
    assert_failure_with(&output, "is corrupted (3 of 14 chunks done)");
    let bytes = fs::read(&g).expect("read");
    assert_eq!(bytes[12], 1, "status must stay 1");
    // Chunks hold 74 nodes: the first three were processed again, the rest not.
    for (node, runs) in [(0, 2), (221, 2), (222, 1), (1000, 1)] {
        assert_eq!(node_word(&bytes, node, 1), runs, "run count of node {node}");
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

/// Asserts that `bytes` is a complete 1001 × 3 graph whose nodes have all been processed `runs`
/// times.
fn assert_complete_after_runs(bytes: &[u8], runs: u32) {
    assert_eq!(bytes.len(), 64 + 54_054);
    assert_eq!(bytes[12..16], [0, 0, 0, 0], "status must be complete");
    for node in 0..1001 {
        assert_eq!(
            node_word(bytes, node, 0),
            node as u32,
            "index of node {node}"
        );
        assert_eq!(node_word(bytes, node, 1), runs, "run count of node {node}");
    }
}

// The file tier counts one step per chunk (14 chunks here); the gpu and ram tiers count each
// chunk once when processed and once when written (28 steps). A Ctrl-C after the last step
// comes after every byte is written, so the run finishes.

#[test]
fn interrupt_after_last_chunk_keeps_new_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (tier, options, steps) in [("file", &FILE_TIER[..], "14"), ("ram", &RAM_TIER[..], "28")] {
        let out = dir.path().join(format!("{tier}.bin"));
        let mut args = vec!["1001", "3", path_str(&out)];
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
    for (tier, options, steps) in [("file", &FILE_TIER[..], "14"), ("ram", &RAM_TIER[..], "28")] {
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

    // 14 chunks processed, then 2 written.
    let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", "16")]);
    assert_failure_with(&output, "is corrupted (2 of 14 chunks done)");
    let bytes = fs::read(&g).expect("read");
    assert_eq!(bytes[12], 1, "status must stay 1");
    // Chunks hold 74 nodes: the first two are written with the new count, the rest not.
    for (node, runs) in [(0, 2), (147, 2), (148, 1), (1000, 1)] {
        assert_eq!(node_word(&bytes, node, 1), runs, "run count of node {node}");
    }
}

#[test]
fn interrupt_while_processing_new_file_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("n.bin");
    let mut args = vec!["1001", "3", path_str(&out)];
    args.extend(RAM_TIER);

    let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", "14")]);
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
    let mut args = vec!["1001", "3", path_str(&out)];
    args.extend(FILE_TIER);

    let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", "3")]);
    assert_failure_with(&output, STOPPING);
    assert_failure_with(&output, "press Ctrl-C again to quit now");
}

#[test]
fn second_interrupt_removes_incomplete_new_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (tier, options, steps) in [("file", &FILE_TIER[..], "3"), ("ram", &RAM_TIER[..], "16")] {
        let out = dir.path().join(format!("{tier}.bin"));
        let mut args = vec!["1001", "3", path_str(&out)];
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
