//! Tests of `job`.

use super::*;

use std::time::Duration;

use crate::app::cli::parse;
use crate::app::cli::testing;
use crate::engine::options::Options;

#[test]
fn parses_process_with_allow_low_disk() {
    assert_eq!(
        parse::parse(&testing::args(&["g.bin", "--allow-low-disk"])).unwrap(),
        Command::Process {
            paths: vec![PathBuf::from("g.bin")],
            ticks: 1,
            options: Options {
                allow_low_disk: true,
                ..Options::default()
            },
        }
    );
}

#[test]
fn parses_ticks_and_model() {
    assert_eq!(
        parse::parse(&testing::args(&[
            "g.bin", "--ticks", "250", "--model", "m.wesl"
        ]))
        .unwrap(),
        Command::Process {
            paths: vec![PathBuf::from("g.bin")],
            ticks: 250,
            options: Options {
                model: Some(PathBuf::from("m.wesl")),
                ..Options::default()
            },
        }
    );
    assert_eq!(
        parse::parse(&testing::args(&["--model", "m.wesl", "10x10", "2"])).unwrap(),
        Command::New {
            shape: testing::shape(&[10, 10], 2),
            network: None,
            out: PathBuf::from("graph.bin"),
            options: Options {
                model: Some(PathBuf::from("m.wesl")),
                ..Options::default()
            },
        }
    );
    assert_eq!(
        parse::parse(&testing::args(&["a.bin", "b.bin", "c.bin", "--ticks", "7"])).unwrap(),
        Command::Process {
            paths: vec![
                PathBuf::from("a.bin"),
                PathBuf::from("b.bin"),
                PathBuf::from("c.bin")
            ],
            ticks: 7,
            options: Options::default(),
        }
    );
    // Two names that aren't a space and a number are two files.
    assert!(matches!(
        parse::parse(&testing::args(&["net.0of2.bin", "net.1of2.bin"])).unwrap(),
        Command::Process { paths, .. } if paths.len() == 2
    ));
    for bad in [
        &["g.bin", "--ticks", "0"][..],
        &["g.bin", "--ticks"],
        &["g.bin", "--ticks", "many"],
        &["g.bin", "--ticks", "1", "--ticks", "2"],
        &["10", "2", "--ticks", "3"],
        &["info", "--ticks", "3"],
        &["info", "--model", "m.wesl"],
        &["monitor", "--ticks", "3"],
        &["monitor", "--model", "m.wesl"],
        &["g.bin", "--model"],
        &["g.bin", "--setup", "s.wesl"],
        &["info", "--setup", "s.wesl"],
        &["monitor", "--setup", "s.wesl"],
        &["digest", "g.bin", "--setup", "s.wesl"],
        &["10", "2", "--setup"],
    ] {
        assert!(
            parse::parse(&testing::args(bad)).is_err(),
            "{bad:?} should fail"
        );
    }
}

#[test]
fn parses_inputs_and_recordings() {
    let command = parse::parse(&testing::args(&[
        "g.bin",
        "--input",
        "in.txt",
        "--record",
        "r.rec",
        "--record-nodes",
        "5..9",
    ]))
    .unwrap();
    let Command::Process { options, .. } = command else {
        panic!("not a run: {command:?}");
    };
    assert_eq!(options.input, Some(PathBuf::from("in.txt")));
    assert_eq!(options.record, Some(PathBuf::from("r.rec")));
    assert_eq!(options.record_nodes, Some(5..9));

    let error = |list: &[&str]| parse::parse(&testing::args(list)).unwrap_err().to_string();
    assert!(error(&["10", "2", "--input", "in.txt"]).contains("only apply when ticks"));
    assert!(error(&["info", "--record", "r.rec"]).contains("only apply when ticks"));
    assert!(error(&["g.bin", "--record-nodes", "0..4"]).contains("needs --record FILE"));
    let outputs = [
        "g.bin",
        "--record-outputs",
        "o.rec",
        "--record-nodes",
        "1..2",
    ];
    let Ok(Command::Process { options, .. }) = parse::parse(&testing::args(&outputs)) else {
        panic!("not a run");
    };
    assert_eq!(options.record_outputs, Some(PathBuf::from("o.rec")));
    assert!(error(&["g.bin", "--record", "r", "--record-nodes", "4"]).contains("FIRST..END"));
}

#[test]
fn parses_adapter_for_both_commands() {
    assert_eq!(
        parse::parse(&testing::args(&["10", "2", "--adapter", "intel"])).unwrap(),
        Command::New {
            shape: testing::shape(&[10], 2),
            network: None,
            out: PathBuf::from("graph.bin"),
            options: Options {
                adapter: Some("intel".to_string()),
                ..Options::default()
            },
        }
    );
    assert_eq!(
        parse::parse(&testing::args(&["g.bin", "--adapter", "AMD Radeon"])).unwrap(),
        Command::Process {
            paths: vec![PathBuf::from("g.bin")],
            ticks: 1,
            options: Options {
                adapter: Some("AMD Radeon".to_string()),
                ..Options::default()
            },
        }
    );
}

#[test]
fn rejects_adapter_with_info() {
    let err = parse::parse(&testing::args(&["info", "--adapter", "intel"]))
        .unwrap_err()
        .to_string();
    assert_eq!(
        err,
        "--adapter only applies when running a job, not to info"
    );
}

#[test]
fn rejects_empty_adapter() {
    for value in ["", "  "] {
        let err = parse::parse(&testing::args(&["10", "2", "--adapter", value]))
            .unwrap_err()
            .to_string();
        assert!(err.contains("--adapter needs a NAME"), "{value:?}: {err}");
    }
}

#[test]
fn rejects_repeated_or_missing_adapter() {
    let twice = parse::parse(&testing::args(&[
        "10",
        "2",
        "--adapter",
        "a",
        "--adapter",
        "b",
    ]))
    .unwrap_err()
    .to_string();
    assert!(twice.contains("given more than once"), "{twice}");
    let missing = parse::parse(&testing::args(&["10", "2", "--adapter"]))
        .unwrap_err()
        .to_string();
    assert!(missing.contains("--adapter needs a NAME"), "{missing}");
}

#[test]
fn parses_the_delay_before_every_tick() {
    assert_eq!(
        parse::parse(&testing::args(&["g.bin", "--ticks", "4", "--delay", "250"])).unwrap(),
        Command::Process {
            paths: vec![PathBuf::from("g.bin")],
            ticks: 4,
            options: Options {
                delay: Some(Duration::from_millis(250)),
                ..Options::default()
            },
        }
    );
    // No wait at all is something to ask for too: it wins over a network file's delay.
    let Ok(Command::Process { options, .. }) =
        parse::parse(&testing::args(&["g.bin", "--delay", "0"]))
    else {
        panic!("not a run");
    };
    assert_eq!(options.delay, Some(Duration::ZERO));
}

#[test]
fn refuses_a_delay_that_is_no_time_or_comes_with_no_tick() {
    let refused: [(&[&str], &str); 7] = [
        (
            &["g.bin", "--delay", "soon"],
            "whole number of milliseconds",
        ),
        (&["g.bin", "--delay", "-5"], "whole number of milliseconds"),
        (&["g.bin", "--delay", "1.5"], "whole number of milliseconds"),
        (&["g.bin", "--delay"], "--delay needs"),
        (&["g.bin", "--delay", "5", "--delay", "6"], "more than once"),
        (&["10x10", "2", "--delay", "5"], "--delay only applies"),
        (&["info", "--delay", "5"], "--delay only applies"),
    ];
    for (list, says) in refused {
        let error = parse::parse(&testing::args(list))
            .expect_err("a refusal")
            .to_string();
        assert!(error.contains(says), "{list:?}: {error}");
    }
}
