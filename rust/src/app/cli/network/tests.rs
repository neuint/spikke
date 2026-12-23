//! Tests of `network`.

use super::*;

use std::path::PathBuf;
use std::time::Duration;

use crate::app::cli::parse;
use crate::app::cli::testing;
use crate::commands::replica::ReplicaOptions;
use crate::engine::network_file::Selection;
use crate::engine::options::Options;

fn parse_ok(list: &[&str]) -> Command {
    parse::parse(&testing::args(list)).expect("a command")
}

#[test]
fn create_takes_a_network_file_and_a_shard_number() {
    assert_eq!(
        parse_ok(&["create", "net.yaml", "--shard", "1", "--adapter", "intel"]),
        Command::Create {
            network: PathBuf::from("net.yaml"),
            out: None,
            selection: Selection {
                shard: Some(1),
                ..Selection::default()
            },
            options: Options {
                adapter: Some("intel".to_string()),
                ..Options::default()
            },
        }
    );
    assert_eq!(
        parse_ok(&[
            "create",
            "net.yaml",
            "out.bin",
            "--replica",
            "1a",
            "--ram-budget",
            "4K"
        ]),
        Command::Create {
            network: PathBuf::from("net.yaml"),
            out: Some(PathBuf::from("out.bin")),
            selection: Selection {
                replica: Some("1a".to_string()),
                ..Selection::default()
            },
            options: Options {
                ram_budget: Some(4096),
                ..Options::default()
            },
        }
    );
    assert_eq!(
        parse_ok(&["create", "net.yaml"]),
        Command::Create {
            network: PathBuf::from("net.yaml"),
            out: None,
            selection: Selection::default(),
            options: Options::default(),
        }
    );
    let refused: [(&[&str], &str); 14] = [
        (&["create"], "NETWORK"),
        (&["create", "net.yaml", "--shard", "1/3"], "the file knows"),
        (&["create", "net.yaml", "--shard", "one"], "--shard"),
        (&["create", "net.yaml", "--model", "m.wesl"], "--model"),
        (&["create", "net.yaml", "--setup", "s.wesl"], "--setup"),
        (&["create", "net.yaml", "--network", "abc"], "--network"),
        (&["create", "net.yaml", "--ticks", "5"], "--ticks"),
        (&["create", "net.yaml", "--delay", "5"], "--delay"),
        (&["create", "net.yaml", "--identity", "k"], "--identity"),
        (&["create", "net.yaml", "--input", "i"], "--input"),
        (
            &["create", "net.yaml", "--allow-low-disk"],
            "--allow-low-disk",
        ),
        (&["create", "net.yaml", "--port", "5"], "--port"),
        (&["create", "net.yaml", "--replica", "a b"], "--replica"),
        (&["create", "a", "b", "c"], "NETWORK"),
    ];
    for (list, says) in refused {
        let error = parse::parse(&testing::args(list))
            .expect_err("a refusal")
            .to_string();
        assert!(error.contains(says), "{list:?}: {error}");
    }
}

#[test]
fn run_and_sync_take_a_network_file() {
    assert_eq!(
        parse_ok(&["run", "net.yaml", "--shard", "1", "--ticks", "100"]),
        Command::Replica {
            ticks: 100,
            options: Options::default(),
            replica: ReplicaOptions {
                network: PathBuf::from("net.yaml"),
                file: None,
                selection: Selection {
                    shard: Some(1),
                    ..Selection::default()
                },
                listen: None,
            },
        }
    );
    let all = [
        "run",
        "net.yaml",
        "p1.bin",
        "--identity",
        "k",
        "--listen",
        "0.0.0.0:7701",
        "--replica",
        "1a",
        "--input",
        "i",
        "--adapter",
        "intel",
        "--delay",
        "40",
    ];
    assert_eq!(
        parse_ok(&all),
        Command::Replica {
            ticks: 1,
            options: Options {
                adapter: Some("intel".to_string()),
                input: Some(PathBuf::from("i")),
                delay: Some(Duration::from_millis(40)),
                ..Options::default()
            },
            replica: ReplicaOptions {
                network: PathBuf::from("net.yaml"),
                file: Some(PathBuf::from("p1.bin")),
                selection: Selection {
                    shard: None,
                    replica: Some("1a".to_string()),
                    identity: Some(PathBuf::from("k")),
                },
                listen: Some("0.0.0.0:7701".to_string()),
            },
        }
    );
    assert_eq!(
        parse_ok(&["sync", "net.yaml", "--replica", "0b"]),
        Command::Sync {
            replica: ReplicaOptions {
                network: PathBuf::from("net.yaml"),
                file: None,
                selection: Selection {
                    replica: Some("0b".to_string()),
                    ..Selection::default()
                },
                listen: None,
            },
        }
    );
    let refused: [(&[&str], &str); 12] = [
        (&["run"], "NETWORK"),
        (&["run", "a", "b", "c"], "NETWORK"),
        (&["run", "net.yaml", "--model", "m.wesl"], "--model"),
        (&["run", "net.yaml", "--setup", "s.wesl"], "--setup"),
        (&["run", "net.yaml", "--network", "ab"], "--network"),
        (&["run", "net.yaml", "--shard", "1/3"], "the file knows"),
        (&["run", "net.yaml", "--port", "1"], "--port"),
        (&["run", "net.yaml", "--name", "x"], "--name"),
        (&["sync"], "NETWORK"),
        (&["sync", "net.yaml", "--ticks", "5"], "sync takes only"),
        (&["sync", "net.yaml", "--adapter", "x"], "sync takes only"),
        (
            &["p.bin", "--manifest", "m", "--identity", "k"],
            "spikke run",
        ),
    ];
    for (list, says) in refused {
        let error = parse::parse(&testing::args(list))
            .expect_err("a refusal")
            .to_string();
        assert!(error.contains(says), "{list:?}: {error}");
    }
}

#[test]
fn a_replica_is_named_only_beside_a_network_file() {
    let error = |list: &[&str]| {
        parse::parse(&testing::args(list))
            .expect_err("a refusal")
            .to_string()
    };
    assert!(error(&["10", "2", "--replica", "0a"]).contains("--replica"));
    assert!(error(&["g.bin", "--replica", "0a"]).contains("--replica"));
    assert!(error(&["monitor", "--replica", "0a"]).contains("monitor takes only"));
    assert!(error(&["a.bin", "--identity", "k"]).contains("spikke run NETWORK"));
    assert!(error(&["a.bin", "--port", "7700"]).contains("only apply to monitor"));
}
