//! Tests of `parse`.

use super::*;

use crate::app::cli::testing;

#[test]
fn parses_monitor_with_files_and_its_options() {
    assert_eq!(
        parse(&testing::args(&["monitor"])).unwrap(),
        Command::Monitor {
            paths: vec![],
            port: 0,
            dev_origin: None,
            link: None,
        }
    );
    let got = parse(&testing::args(&[
        "--port",
        "7700",
        "monitor",
        "a.bin",
        "--dev-origin",
        "http://localhost:3000/",
        "b.bin",
    ]))
    .unwrap();
    assert_eq!(
        got,
        Command::Monitor {
            paths: vec![PathBuf::from("a.bin"), PathBuf::from("b.bin")],
            port: 7700,
            dev_origin: Some("http://localhost:3000".to_string()),
            link: None,
        }
    );
}

#[test]
fn parses_keys_and_the_link_options_of_monitor() {
    assert_eq!(
        parse(&testing::args(&["key", "new", "a.key"])).unwrap(),
        Command::Key {
            action: KeyAction::New,
            path: PathBuf::from("a.key"),
        }
    );
    assert_eq!(
        parse(&testing::args(&["key", "show", "a.key"])).unwrap(),
        Command::Key {
            action: KeyAction::Show,
            path: PathBuf::from("a.key"),
        }
    );
    let got = parse(&testing::args(&[
        "monitor",
        "g.bin",
        "--identity",
        "a.key",
        "--listen",
        "0.0.0.0:7701",
        "--peers",
        "peers.txt",
        "--name",
        "fra",
    ]))
    .unwrap();
    assert_eq!(
        got,
        Command::Monitor {
            paths: vec![PathBuf::from("g.bin")],
            port: 0,
            dev_origin: None,
            link: Some(LinkOptions {
                identity: PathBuf::from("a.key"),
                listen: Some("0.0.0.0:7701".to_string()),
                peers: Some(PathBuf::from("peers.txt")),
                name: Some("fra".to_string()),
            }),
        }
    );
    let error = |list: &[&str]| parse(&testing::args(list)).unwrap_err().to_string();
    assert!(error(&["key", "drop", "a.key"]).contains("key new FILE or key show FILE"));
    assert!(error(&["monitor", "--listen", "0.0.0.0:7701"]).contains("need --identity"));
    assert!(error(&["monitor", "--identity", "k", "--listen", "7701"]).contains("HOST:PORT"));
    assert!(error(&["monitor", "--identity", "k", "--name", "a b"]).contains("--name is made"));
    assert!(error(&["g.bin", "--identity", "k"]).contains("only apply to monitor"));
}

#[test]
fn refuses_bad_monitor_options() {
    let error = |list: &[&str]| parse(&testing::args(list)).unwrap_err().to_string();
    assert!(error(&["monitor", "--port"]).contains("--port needs"));
    assert!(error(&["monitor", "--port", "70000"]).contains("0 to 65535"));
    assert!(error(&["monitor", "--port", "1", "--port", "2"]).contains("more than once"));
    assert!(error(&["monitor", "--dev-origin", "localhost:3000"]).contains("needs a URL"));
    assert!(error(&["monitor", "a.bin", "--ram-budget", "1M"]).contains("monitor takes only"));
    assert!(error(&["a.bin", "--port", "7700"]).contains("only apply to monitor"));
    assert!(error(&["1000", "3", "--dev-origin", "http://x"]).contains("only apply to monitor"));
}

#[test]
fn parses_digest() {
    assert_eq!(
        parse(&testing::args(&["digest", "a.bin", "b.bin"])).unwrap(),
        Command::Digest {
            paths: vec![PathBuf::from("a.bin"), PathBuf::from("b.bin")],
        }
    );
    for bad in [
        &["digest"][..],
        &["digest", "a.bin", "--ticks", "2"],
        &["digest", "a.bin", "--ram-budget", "1G"],
        &["digest", "a.bin", "--port", "1"],
    ] {
        assert!(parse(&testing::args(bad)).is_err(), "{bad:?} should fail");
    }
}
