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
    assert_eq!(node_word(&bytes_a, 1000, 0), 1000);
    assert_eq!(node_word(&bytes_a, 1000, 1), 1);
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
        ("interrupted while overwriting", {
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

    assert_failure_with(&spikke(&[path_str(&g)], &[]), "g.bin");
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
    assert_eq!(fs::read(&g).expect("read")[12], 1, "status must stay 1");

    assert_failure_with(
        &spikke(&[path_str(&g)], &[]),
        "interrupted while overwriting",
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
