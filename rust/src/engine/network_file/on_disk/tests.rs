//! Tests of `on_disk`: where a network file's paths lead, and what a machine runs with.

use super::*;

use std::fs;
use std::time::Duration;

/// Three shards, the first with a replica that says where its file is and what it runs with.
const THREE: &str = "\
space: 7x11x13
edges: 3
shards: 3
model: m.wesl
setup: [a.wesl, /abs/b.wesl]
replicas:
  - name: 0a
    shard: 0
    address: 127.0.0.1:7001
    key: ed25519:0101010101010101010101010101010101010101010101010101010101010101
    file: data/p0.bin
    adapter: intel
    ram-budget: 1G
    gpu-budget: 64M
  - name: 1a
    shard: 1
    address: 127.0.0.1:7002
    key: ed25519:0202020202020202020202020202020202020202020202020202020202020202
  - name: 2a
    shard: 2
    address: 127.0.0.1:7003
    key: ed25519:0303030303030303030303030303030303030303030303030303030303030303
";

fn written(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, text).expect("write the network file");
    path
}

#[test]
fn paths_of_the_file_are_from_its_folder() {
    let dir = tempfile::tempdir().expect("tempdir");
    let on_disk = read(&written(dir.path(), "net.yaml", THREE)).expect("a network file");
    assert_eq!(on_disk.path(), dir.path().join("net.yaml"));
    assert_eq!(on_disk.resolve("m.wesl"), dir.path().join("m.wesl"));
    assert_eq!(on_disk.resolve("/abs/m.wesl"), PathBuf::from("/abs/m.wesl"));
    assert_eq!(on_disk.default_file(1), dir.path().join("net.1of3.bin"));
    let next = read(&written(dir.path(), "net.yaml.next", THREE)).expect("a network file");
    assert_eq!(next.default_file(1), dir.path().join("net.1of3.bin"));
    let one = written(dir.path(), "one.yml", "space: 4x4\nedges: 1\n");
    let one = read(&one).expect("a network file");
    assert_eq!(one.default_file(0), dir.path().join("one.bin"));
    // A file named without a folder is in the working folder.
    let bare = OnDisk {
        file: one.file().clone(),
        path: PathBuf::from("net.yaml"),
    };
    assert_eq!(bare.resolve("m.wesl"), PathBuf::from("m.wesl"));
    assert_eq!(bare.default_file(0), PathBuf::from("net.bin"));
}

#[test]
fn a_shard_file_is_the_one_given_then_the_replicas_then_the_default() {
    let dir = tempfile::tempdir().expect("tempdir");
    let on_disk = read(&written(dir.path(), "net.yaml", THREE)).expect("a network file");
    let replica = |name: &str| on_disk.manifest().replica_named(name);
    let given = Path::new("x.bin");
    assert_eq!(on_disk.shard_file(0, replica("0a"), Some(given)), given);
    assert_eq!(
        on_disk.shard_file(0, replica("0a"), None),
        dir.path().join("data/p0.bin")
    );
    assert_eq!(
        on_disk.shard_file(1, replica("1a"), None),
        dir.path().join("net.1of3.bin")
    );
    assert_eq!(
        on_disk.shard_file(0, None, None),
        dir.path().join("net.0of3.bin")
    );
}

#[test]
fn a_machine_runs_with_its_flags_then_its_replicas_settings() {
    let dir = tempfile::tempdir().expect("tempdir");
    let on_disk = read(&written(dir.path(), "net.yaml", THREE)).expect("a network file");
    let own = on_disk.manifest().replica_named("0a");
    let flags = Options {
        adapter: Some("amd".to_string()),
        ..Options::default()
    };
    let options = on_disk.options(own, &flags);
    assert_eq!(options.adapter.as_deref(), Some("amd"));
    assert_eq!(options.ram_budget, Some(1 << 30));
    assert_eq!(options.gpu_budget, Some(64 << 20));
    // The model and the set-up files are the file's, from its folder.
    assert_eq!(options.model, Some(dir.path().join("m.wesl")));
    assert_eq!(
        options.setups,
        [dir.path().join("a.wesl"), PathBuf::from("/abs/b.wesl")]
    );
    // Without a replica: the flags, and the file's model.
    let flags = Options {
        ram_budget: Some(5),
        ..Options::default()
    };
    let options = on_disk.options(None, &flags);
    assert_eq!(
        (options.adapter, options.ram_budget, options.gpu_budget),
        (None, Some(5), None)
    );
    assert_eq!(options.model, Some(dir.path().join("m.wesl")));
    // A replica that says nothing of itself adds nothing.
    let plain = on_disk.options(on_disk.manifest().replica_named("1a"), &Options::default());
    assert_eq!((plain.adapter, plain.ram_budget), (None, None));
}

#[test]
fn a_file_that_cannot_be_read_is_named() {
    let dir = tempfile::tempdir().expect("tempdir");
    let missing = dir.path().join("none.yaml");
    let error = read(&missing).expect_err("no file").to_string();
    assert!(error.starts_with(&missing.display().to_string()), "{error}");
    let bad = written(dir.path(), "bad.yaml", "space: 7x11x13\nedges: 0\n");
    let error = read(&bad).expect_err("a bad file").to_string();
    assert!(
        error.starts_with(&bad.display().to_string()) && error.contains("line 2"),
        "{error}"
    );
}

#[test]
fn a_run_waits_as_its_flag_says_then_as_the_file_says() {
    let dir = tempfile::tempdir().expect("tempdir");
    let paced = format!("{THREE}delay: 250\n");
    let on_disk = read(&written(dir.path(), "net.yaml", &paced)).expect("a network file");
    let own = on_disk.manifest().replica_named("0a");
    let of_file = Some(Duration::from_millis(250));
    assert_eq!(on_disk.options(own, &Options::default()).delay, of_file);
    assert_eq!(on_disk.options(None, &Options::default()).delay, of_file);
    // A flag wins, also the one that asks for no wait.
    for flag in [Duration::from_millis(40), Duration::ZERO] {
        let flags = Options {
            delay: Some(flag),
            ..Options::default()
        };
        assert_eq!(on_disk.options(own, &flags).delay, Some(flag));
    }
    // A file that names no delay leaves the flag's, or none.
    let plain = read(&written(dir.path(), "plain.yaml", THREE)).expect("a network file");
    assert_eq!(plain.options(own, &Options::default()).delay, None);
}
