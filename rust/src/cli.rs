//! Command-line parsing: turns the argument list into a [`Command`], without touching the disk.

use std::path::PathBuf;

use crate::format::{Dimensions, Shape};
use crate::gpu;

/// Output file used by the `SPACE EDGES` form when no path is given.
const DEFAULT_OUT: &str = "graph.bin";

/// Settings shared by the commands that run a job.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Options {
    /// Cap on host memory per chunk, in bytes (`--ram-budget`).
    pub ram_budget: Option<u64>,
    /// Cap on GPU memory per chunk, in bytes (`--gpu-budget`).
    pub gpu_budget: Option<u64>,
    /// Proceed in place even when free disk space is low (`--allow-low-disk`).
    pub allow_low_disk: bool,
    /// Part of the adapter line `spikke info` prints, to pick that adapter
    /// (`--adapter`); `None` picks the high-performance adapter.
    pub adapter: Option<String>,
}

/// What the user asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Print usage.
    Help,
    /// List the WebGPU adapters.
    Info,
    /// Create a new graph file of the given shape and process it.
    New {
        /// Space of the nodes, and edges per node.
        shape: Shape,
        /// File to create.
        out: PathBuf,
        /// Budgets.
        options: Options,
    },
    /// Process an existing graph file in place.
    Process {
        /// File to overwrite.
        path: PathBuf,
        /// Budgets and disk-space override.
        options: Options,
    },
}

/// Parses the arguments after the program name. Flags may appear anywhere.
pub fn parse(args: &[String]) -> gpu::Result<Command> {
    let mut options = Options::default();
    let mut seen_ram = false;
    let mut seen_gpu = false;
    let mut positionals: Vec<&str> = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "--ram-budget" | "--gpu-budget" => {
                let (seen, slot) = if arg == "--ram-budget" {
                    (&mut seen_ram, &mut options.ram_budget)
                } else {
                    (&mut seen_gpu, &mut options.gpu_budget)
                };
                if *seen {
                    return Err(format!("{arg} given more than once (try --help)").into());
                }
                *seen = true;
                let value = iter
                    .next()
                    .ok_or_else(|| format!("{arg} needs a SIZE (try --help)"))?;
                *slot = Some(parse_size(value).map_err(|err| format!("{arg}: {err}"))?);
            }
            "--adapter" => {
                if options.adapter.is_some() {
                    return Err("--adapter given more than once (try --help)".into());
                }
                let name = iter
                    .next()
                    .filter(|name| !name.trim().is_empty())
                    .ok_or("--adapter needs a NAME (try --help)")?;
                options.adapter = Some(name.clone());
            }
            "--allow-low-disk" => {
                if options.allow_low_disk {
                    return Err("--allow-low-disk given more than once (try --help)".into());
                }
                options.allow_low_disk = true;
            }
            flag if flag.starts_with("--") => {
                return Err(format!("unknown option '{flag}' (try --help)").into());
            }
            other => positionals.push(other),
        }
    }

    match positionals.as_slice() {
        [] => Ok(Command::Help),
        ["info"] if options.adapter.is_some() => {
            Err("--adapter only applies when running a job, not to info".into())
        }
        ["info"] => Ok(Command::Info),
        [path] => Ok(Command::Process {
            path: PathBuf::from(path),
            options,
        }),
        [space, edges] | [space, edges, _] => {
            if options.allow_low_disk {
                return Err(
                    "--allow-low-disk only applies when overwriting a file in place".into(),
                );
            }
            let dimensions: Dimensions = space.parse().map_err(|err| format!("SPACE: {err}"))?;
            let shape = Shape::try_new(dimensions, parse_count("EDGES", edges)?)?;
            let out = PathBuf::from(positionals.get(2).copied().unwrap_or(DEFAULT_OUT));
            Ok(Command::New {
                shape,
                out,
                options,
            })
        }
        _ => Err("expected SPACE EDGES [OUT], FILE, or info (try --help)".into()),
    }
}

fn parse_count(name: &str, text: &str) -> gpu::Result<u64> {
    match text.parse::<u64>() {
        Ok(count) if count > 0 => Ok(count),
        _ => Err(format!("{name} must be a whole number of at least 1, got '{text}'").into()),
    }
}

/// Parses a size: plain bytes, or a number with a `K`, `M` or `G` suffix (powers of 1024, case
/// insensitive). Zero, overflow and anything else are errors.
pub fn parse_size(text: &str) -> gpu::Result<u64> {
    let bad = || format!("size must be bytes or a number with K, M or G suffix, got '{text}'");
    let (digits, multiplier) = match text.chars().last().map(|c| c.to_ascii_uppercase()) {
        Some('K') => (&text[..text.len() - 1], 1u64 << 10),
        Some('M') => (&text[..text.len() - 1], 1 << 20),
        Some('G') => (&text[..text.len() - 1], 1 << 30),
        _ => (text, 1),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad().into());
    }
    let value: u64 = digits.parse().map_err(|_| bad())?;
    match value.checked_mul(multiplier) {
        Some(bytes) if bytes > 0 => Ok(bytes),
        Some(_) => Err(format!("size must be at least 1 byte, got '{text}'").into()),
        None => Err(format!("size '{text}' is too large").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn shape(sizes: &[u32], edges: u64) -> Shape {
        Shape::try_new(Dimensions::try_new(sizes).unwrap(), edges).unwrap()
    }

    #[test]
    fn parses_new_with_default_out() {
        assert_eq!(
            parse(&args(&["1000", "3"])).unwrap(),
            Command::New {
                shape: shape(&[1000], 3),
                out: PathBuf::from("graph.bin"),
                options: Options::default(),
            }
        );
    }

    #[test]
    fn parses_new_with_out_and_budgets_anywhere() {
        let got = parse(&args(&[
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
                shape: shape(&[1000], 3),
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
    fn parses_process_with_allow_low_disk() {
        assert_eq!(
            parse(&args(&["g.bin", "--allow-low-disk"])).unwrap(),
            Command::Process {
                path: PathBuf::from("g.bin"),
                options: Options {
                    allow_low_disk: true,
                    ..Options::default()
                },
            }
        );
    }

    #[test]
    fn info_and_help() {
        assert_eq!(parse(&args(&[])).unwrap(), Command::Help);
        assert_eq!(parse(&args(&["-h"])).unwrap(), Command::Help);
        assert_eq!(parse(&args(&["--help"])).unwrap(), Command::Help);
        assert_eq!(parse(&args(&["info"])).unwrap(), Command::Info);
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
            assert!(parse(&args(bad)).is_err(), "{bad:?} should fail");
        }
        let err = parse(&args(&["--foo", "g.bin"])).unwrap_err().to_string();
        assert_eq!(err, "unknown option '--foo' (try --help)");
        let err = parse(&args(&["x", "2"])).unwrap_err().to_string();
        assert_eq!(
            err,
            "SPACE: a space is 1 to 5 sizes joined by 'x', like 1000 or 64x64x16, got 'x'"
        );
        let err = parse(&args(&["70000", "2"])).unwrap_err().to_string();
        assert!(err.contains("outside 1..=65536"), "{err}");
        let err = parse(&args(&["10", "0"])).unwrap_err().to_string();
        assert_eq!(err, "EDGES must be a whole number of at least 1, got '0'");
        let err = parse(&args(&["65536x65536x65536x65535", "2"]))
            .unwrap_err()
            .to_string();
        assert!(err.contains("graph too large"), "{err}");
    }

    #[test]
    fn parses_multidimensional_space() {
        assert_eq!(
            parse(&args(&["64x64x16", "3", "a.bin"])).unwrap(),
            Command::New {
                shape: shape(&[64, 64, 16], 3),
                out: PathBuf::from("a.bin"),
                options: Options::default(),
            }
        );
    }

    #[test]
    fn parses_adapter_for_both_commands() {
        assert_eq!(
            parse(&args(&["10", "2", "--adapter", "intel"])).unwrap(),
            Command::New {
                shape: shape(&[10], 2),
                out: PathBuf::from("graph.bin"),
                options: Options {
                    adapter: Some("intel".to_string()),
                    ..Options::default()
                },
            }
        );
        assert_eq!(
            parse(&args(&["g.bin", "--adapter", "AMD Radeon"])).unwrap(),
            Command::Process {
                path: PathBuf::from("g.bin"),
                options: Options {
                    adapter: Some("AMD Radeon".to_string()),
                    ..Options::default()
                },
            }
        );
    }

    #[test]
    fn rejects_adapter_with_info() {
        let err = parse(&args(&["info", "--adapter", "intel"]))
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
            let err = parse(&args(&["10", "2", "--adapter", value]))
                .unwrap_err()
                .to_string();
            assert!(err.contains("--adapter needs a NAME"), "{value:?}: {err}");
        }
    }

    #[test]
    fn rejects_repeated_or_missing_adapter() {
        let twice = parse(&args(&["10", "2", "--adapter", "a", "--adapter", "b"]))
            .unwrap_err()
            .to_string();
        assert!(twice.contains("given more than once"), "{twice}");
        let missing = parse(&args(&["10", "2", "--adapter"]))
            .unwrap_err()
            .to_string();
        assert!(missing.contains("--adapter needs a NAME"), "{missing}");
    }

    #[test]
    fn sizes() {
        assert_eq!(parse_size("512").unwrap(), 512);
        assert_eq!(parse_size("4K").unwrap(), 4096);
        assert_eq!(parse_size("16k").unwrap(), 16384);
        assert_eq!(parse_size("2M").unwrap(), 2_097_152);
        assert_eq!(parse_size("1G").unwrap(), 1_073_741_824);
        for bad in [
            "0",
            "0K",
            "G",
            "",
            "1T",
            "1.5G",
            "-1",
            "+1K",
            "99999999999G",
        ] {
            assert!(parse_size(bad).is_err(), "{bad:?} should fail");
        }
    }
}
