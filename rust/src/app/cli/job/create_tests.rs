//! Tests of `job`.

use super::*;

use crate::app::cli::parse;
use crate::app::cli::testing;
use crate::engine::options::Options;

#[test]
fn parses_new_with_default_out() {
    assert_eq!(
        parse::parse(&testing::args(&["1000", "3"])).unwrap(),
        Command::New {
            shape: testing::shape(&[1000], 3),
            network: None,
            out: PathBuf::from("graph.bin"),
            options: Options::default(),
        }
    );
}

#[test]
fn parses_shards_and_networks() {
    let got = parse::parse(&testing::args(&[
        "10x10",
        "2",
        "--shard",
        "1/4",
        "--network",
        "00ff",
    ]))
    .unwrap();
    let dimensions = Dimensions::try_new(&[10, 10]).unwrap();
    let shard = Shard::try_new(1, 4).unwrap();
    assert_eq!(
        got,
        Command::New {
            shape: Shape::try_new_shard(dimensions, 2, shard, 0).unwrap(),
            network: Some(0xff),
            out: PathBuf::from("graph.1of4.bin"),
            options: Options::default(),
        }
    );
    let error = |list: &[&str]| parse::parse(&testing::args(list)).unwrap_err().to_string();
    assert!(error(&["10", "2", "--shard", "4/4"]).contains("--shard: shard 4 of 4"));
    assert!(error(&["10", "2", "--shard", "half"]).contains("a shard is K/N"));
    assert!(error(&["10", "2", "--network", "xyz"]).contains("16 hex digits"));
    assert!(error(&["2", "1", "--shard", "0/3"]).contains("would be empty"));
    assert!(error(&["g.bin", "--shard", "0/2"]).contains("only apply when creating"));
    assert!(error(&["monitor", "--shard", "0/2"]).contains("monitor takes only"));
}

#[test]
fn parses_new_with_out_and_budgets_anywhere() {
    let got = parse::parse(&testing::args(&[
        "--gpu-budget",
        "4K",
        "1000",
        "3",
        "a.bin",
        "--ram-budget",
        "16K",
    ]))
    .unwrap();
    assert_eq!(
        got,
        Command::New {
            shape: testing::shape(&[1000], 3),
            network: None,
            out: PathBuf::from("a.bin"),
            options: Options {
                ram_budget: Some(16384),
                gpu_budget: Some(4096),
                ..Options::default()
            },
        }
    );
}

#[test]
fn parses_set_up_files_in_their_order() {
    let Command::New { options, .. } = parse::parse(&testing::args(&[
        "10x10", "2", "g.bin", "--setup", "a.wesl", "--model", "m.wesl", "--setup", "b.wesl",
    ]))
    .unwrap() else {
        panic!("SPACE EDGES OUT creates a file");
    };
    assert_eq!(
        options.setups,
        [PathBuf::from("a.wesl"), PathBuf::from("b.wesl")]
    );
    let err = parse::parse(&testing::args(&["g.bin", "--setup", "a.wesl"])).unwrap_err();
    assert!(
        err.to_string().contains("only applies when creating"),
        "{err}"
    );
}

#[test]
fn info_and_help() {
    assert_eq!(parse::parse(&testing::args(&[])).unwrap(), Command::Help);
    assert_eq!(
        parse::parse(&testing::args(&["-h"])).unwrap(),
        Command::Help
    );
    assert_eq!(
        parse::parse(&testing::args(&["--help"])).unwrap(),
        Command::Help
    );
    assert_eq!(
        parse::parse(&testing::args(&["info"])).unwrap(),
        Command::Info
    );
}

#[test]
fn rejects_bad_input() {
    for bad in [
        &["0", "3"][..],
        &["10", "x"],
        &["1", "2", "3", "4"],
        &["1000", "3", "--allow-low-disk"],
        &["g.bin", "--ram-budget"],
        &["g.bin", "--ram-budget", "1K", "--ram-budget", "2K"],
        &["g.bin", "--allow-low-disk", "--allow-low-disk"],
        &["g.bin", "--ram-budget", "0"],
    ] {
        assert!(
            parse::parse(&testing::args(bad)).is_err(),
            "{bad:?} should fail"
        );
    }
    let err = parse::parse(&testing::args(&["--foo", "g.bin"]))
        .unwrap_err()
        .to_string();
    assert_eq!(err, "unknown option '--foo' (try --help)");
    let err = parse::parse(&testing::args(&["x", "2"]))
        .unwrap_err()
        .to_string();
    assert_eq!(
        err,
        "SPACE: a space is sizes joined by 'x', one for each dimension, like 1000 or 64x64x16, \
         got 'x'"
    );
    let err = parse::parse(&testing::args(&["70000", "2"]))
        .unwrap_err()
        .to_string();
    assert!(err.contains("outside 1..=65536"), "{err}");
    let err = parse::parse(&testing::args(&["10", "0"]))
        .unwrap_err()
        .to_string();
    assert_eq!(err, "EDGES must be a whole number of at least 1, got '0'");
    let err = parse::parse(&testing::args(&["65536x65536x65536x65535", "2"]))
        .unwrap_err()
        .to_string();
    assert!(err.contains("graph too large"), "{err}");
}

#[test]
fn parses_multidimensional_space() {
    assert_eq!(
        parse::parse(&testing::args(&["64x64x16", "3", "a.bin"])).unwrap(),
        Command::New {
            shape: testing::shape(&[64, 64, 16], 3),
            network: None,
            out: PathBuf::from("a.bin"),
            options: Options::default(),
        }
    );
}
