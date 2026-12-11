//! Command-line parsing: turns the argument list into a [`Command`], without touching the disk.

use std::ops::Range;
use std::path::PathBuf;

use crate::format::{Dimensions, Shape, Shard};
use crate::gpu;
use crate::link;
use crate::recorder;
use crate::replica::ReplicaOptions;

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
    /// The model's WESL file (`--model`); `None` is the built-in model.
    pub model: Option<PathBuf>,
    /// Set-up files (`--setup`, any number), in the order they are applied to a new file.
    pub setups: Vec<PathBuf>,
    /// Signals from outside, added while ticks run (`--input`).
    pub input: Option<PathBuf>,
    /// Where the node records after every tick are appended (`--record`).
    pub record: Option<PathBuf>,
    /// Where the outputs of the nodes in every tick are appended (`--record-outputs`).
    pub record_outputs: Option<PathBuf>,
    /// The nodes that are recorded (`--record-nodes`); `None` is every node of the run.
    pub record_nodes: Option<Range<u64>>,
}

const FEEDS_ONLY_WITH_TICKS: &str = "--input, --record, --record-outputs and --record-nodes only \
    apply when ticks of existing files run, not to a new file (try --help)";

/// What the user asked for.
// A shape holds the size of every dimension a space can have; there is one command per run.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Print usage.
    Help,
    /// List the WebGPU adapters.
    Info,
    /// Create a new graph file of the given shape, filled in by the model.
    New {
        /// Space of the nodes, edges per node, and the shard to create (`--shard`). Its network
        /// id is 0 until the run fills it in.
        shape: Shape,
        /// The network this file is a part of (`--network`); `None` starts a new network.
        network: Option<u64>,
        /// File to create.
        out: PathBuf,
        /// Budgets.
        options: Options,
    },
    /// Run ticks of an existing graph file, in place; or of several files, the shards of one
    /// network, together.
    Process {
        /// Files to overwrite: at least one.
        paths: Vec<PathBuf>,
        /// Ticks to run (`--ticks`).
        ticks: u64,
        /// Budgets and disk-space override.
        options: Options,
    },
    /// Serve the monitor's web page over graph files.
    Monitor {
        /// The files to show.
        paths: Vec<PathBuf>,
        /// Port to listen on (`--port`); 0 picks any free port.
        port: u16,
        /// One more origin whose pages may read the answers (`--dev-origin`): the web
        /// application's development server.
        dev_origin: Option<String>,
        /// This machine among its peers; `None` shows this machine's files only.
        link: Option<LinkOptions>,
    },
    /// Run ticks of one shard file as a replica of a run of several processes.
    Replica {
        /// The shard file to overwrite.
        path: PathBuf,
        /// Ticks to run (`--ticks`).
        ticks: u64,
        /// Budgets and disk-space override.
        options: Options,
        /// The run this process is a replica in.
        replica: ReplicaOptions,
    },
    /// Bring a shard file to where the running replicas of its shard are.
    Sync {
        /// The shard file to overwrite.
        path: PathBuf,
        /// The run whose replicas are asked.
        replica: ReplicaOptions,
    },
    /// Print the digest of a network's state.
    Digest {
        /// The whole network in one file, or every part of it.
        paths: Vec<PathBuf>,
    },
    /// Make or show a key pair.
    Key {
        /// What to do with the key file.
        action: KeyAction,
        /// The key file.
        path: PathBuf,
    },
}

/// What `spikke key` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    /// Make a new key pair in a new file.
    New,
    /// Print the public key of an existing file.
    Show,
}

/// How a monitor takes part in the encrypted link between machines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkOptions {
    /// The file with this machine's key pair (`--identity`).
    pub identity: PathBuf,
    /// `host:port` to accept peers on (`--listen`); `None` only asks, and is never asked.
    pub listen: Option<String>,
    /// The file listing the other machines (`--peers`); `None` means no peers yet.
    pub peers: Option<PathBuf>,
    /// What this machine's own files are listed under (`--name`).
    pub name: Option<String>,
}

/// Parses the arguments after the program name. Flags may appear anywhere.
pub fn parse(args: &[String]) -> gpu::Result<Command> {
    let mut options = Options::default();
    let mut seen_ram = false;
    let mut seen_gpu = false;
    let mut port: Option<u16> = None;
    let mut dev_origin: Option<String> = None;
    let mut shard: Option<Shard> = None;
    let mut network: Option<u64> = None;
    let mut identity: Option<PathBuf> = None;
    let mut listen: Option<String> = None;
    let mut peers: Option<PathBuf> = None;
    let mut name: Option<String> = None;
    let mut ticks: Option<u64> = None;
    let mut manifest: Option<PathBuf> = None;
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
            "--model" => {
                let value = once(arg, options.model.is_some(), iter.next(), "FILE")?;
                options.model = Some(PathBuf::from(value));
            }
            "--setup" => {
                let value = iter
                    .next()
                    .filter(|value| !value.trim().is_empty())
                    .ok_or("--setup needs a FILE (try --help)")?;
                options.setups.push(PathBuf::from(value));
            }
            "--input" => {
                let value = once(arg, options.input.is_some(), iter.next(), "FILE")?;
                options.input = Some(PathBuf::from(value));
            }
            "--record" => {
                let value = once(arg, options.record.is_some(), iter.next(), "FILE")?;
                options.record = Some(PathBuf::from(value));
            }
            "--record-outputs" => {
                let given = options.record_outputs.is_some();
                let value = once(arg, given, iter.next(), "FILE")?;
                options.record_outputs = Some(PathBuf::from(value));
            }
            "--record-nodes" => {
                let given = options.record_nodes.is_some();
                let value = once(arg, given, iter.next(), "FIRST..END")?;
                options.record_nodes = Some(recorder::parse_range(value)?);
            }
            "--ticks" => {
                let value = once(arg, ticks.is_some(), iter.next(), "NUMBER")?;
                ticks = Some(parse_count("--ticks", value)?);
            }
            "--port" => {
                if port.is_some() {
                    return Err("--port given more than once (try --help)".into());
                }
                let value = iter.next().ok_or("--port needs a NUMBER (try --help)")?;
                port = Some(value.parse::<u16>().map_err(|_| {
                    format!("--port must be a number from 0 to 65535, got '{value}'")
                })?);
            }
            "--dev-origin" => {
                if dev_origin.is_some() {
                    return Err("--dev-origin given more than once (try --help)".into());
                }
                let value = iter
                    .next()
                    .filter(|value| value.starts_with("http://") || value.starts_with("https://"))
                    .ok_or("--dev-origin needs a URL such as http://localhost:3000 (try --help)")?;
                dev_origin = Some(value.trim_end_matches('/').to_string());
            }
            "--shard" => {
                let value = once(arg, shard.is_some(), iter.next(), "K/N")?;
                shard = Some(value.parse().map_err(|err| format!("--shard: {err}"))?);
            }
            "--network" => {
                let value = once(arg, network.is_some(), iter.next(), "ID")?;
                let id = u64::from_str_radix(value, 16)
                    .ok()
                    .filter(|_| value.len() <= 16);
                network = Some(id.ok_or_else(|| {
                    format!(
                        "--network is up to 16 hex digits, as printed at creation, got '{value}'"
                    )
                })?);
            }
            "--manifest" => {
                let value = once(arg, manifest.is_some(), iter.next(), "FILE")?;
                manifest = Some(PathBuf::from(value));
            }
            "--identity" => {
                let value = once(arg, identity.is_some(), iter.next(), "FILE")?;
                identity = Some(PathBuf::from(value));
            }
            "--peers" => {
                let value = once(arg, peers.is_some(), iter.next(), "FILE")?;
                peers = Some(PathBuf::from(value));
            }
            "--listen" => {
                let value = once(arg, listen.is_some(), iter.next(), "ADDRESS")?;
                let has_port = value
                    .rsplit_once(':')
                    .is_some_and(|(host, port)| !host.is_empty() && port.parse::<u16>().is_ok());
                if !has_port {
                    return Err(
                        format!("--listen is HOST:PORT, like 0.0.0.0:7701, got '{value}'").into(),
                    );
                }
                listen = Some(value.clone());
            }
            "--name" => {
                let value = once(arg, name.is_some(), iter.next(), "NAME")?;
                if !link::is_name(value) {
                    return Err(format!(
                        "--name is made of letters, digits, '.', '_' and '-', got '{value}'"
                    )
                    .into());
                }
                name = Some(value.clone());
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

    let job_options_given =
        options != Options::default() || shard.is_some() || network.is_some() || ticks.is_some();
    let link_options_given =
        identity.is_some() || listen.is_some() || peers.is_some() || name.is_some();
    if let ["monitor", paths @ ..] = positionals.as_slice() {
        if job_options_given {
            return Err(
                "monitor takes only --port, --dev-origin, --identity, --listen, --peers \
                        and --name (try --help)"
                    .into(),
            );
        }
        let link = match identity {
            Some(identity) => Some(LinkOptions {
                identity,
                listen,
                peers,
                name,
            }),
            None if link_options_given => {
                return Err(
                    "--listen, --peers and --name need --identity FILE: the key this \
                            machine proves to the others (make one with spikke key new FILE)"
                        .into(),
                );
            }
            None => None,
        };
        return Ok(Command::Monitor {
            paths: paths.iter().map(PathBuf::from).collect(),
            port: port.unwrap_or(0),
            dev_origin,
            link,
        });
    }
    if let Some(manifest) = manifest {
        if port.is_some() || dev_origin.is_some() || peers.is_some() || name.is_some() {
            return Err(
                "--port, --dev-origin, --peers and --name only apply to monitor (try --help)"
                    .into(),
            );
        }
        let identity = identity.ok_or(
            "--manifest needs --identity FILE: the key this replica proves to the others and \
             signs its votes with (make one with spikke key new FILE)",
        )?;
        let replica = ReplicaOptions {
            manifest,
            identity,
            listen,
        };
        return match positionals.as_slice() {
            ["sync", path] if job_options_given => {
                let _ = path;
                Err("sync takes only --manifest and --identity (try --help)".into())
            }
            ["sync", path] => Ok(Command::Sync {
                path: PathBuf::from(path),
                replica,
            }),
            [path] if shard.is_none() && network.is_none() && *path != "sync" => {
                Ok(Command::Replica {
                    path: PathBuf::from(path),
                    ticks: ticks.unwrap_or(1),
                    options,
                    replica,
                })
            }
            _ => Err(
                "with --manifest, name the one shard file this replica runs, or sync FILE \
                 (try --help)"
                    .into(),
            ),
        };
    }
    if let ["sync", ..] = positionals.as_slice() {
        return Err("sync needs --manifest FILE and --identity FILE (try --help)".into());
    }
    if port.is_some() || dev_origin.is_some() || link_options_given {
        return Err(
            "--port, --dev-origin, --peers and --name only apply to monitor, --identity and \
             --listen to monitor and to a replica (--manifest) (try --help)"
                .into(),
        );
    }
    if let ["digest", paths @ ..] = positionals.as_slice() {
        if job_options_given {
            return Err("digest takes no options (try --help)".into());
        }
        if paths.is_empty() {
            return Err("digest needs the file of a network, or all its parts (try --help)".into());
        }
        return Ok(Command::Digest {
            paths: paths.iter().map(PathBuf::from).collect(),
        });
    }
    if let ["key", action, path] = positionals.as_slice() {
        let action = match *action {
            "new" => KeyAction::New,
            "show" => KeyAction::Show,
            _ => return Err("expected key new FILE or key show FILE (try --help)".into()),
        };
        if job_options_given {
            return Err("key takes no options (try --help)".into());
        }
        return Ok(Command::Key {
            action,
            path: PathBuf::from(path),
        });
    }
    // `SPACE EDGES [OUT]` creates; anything else names files to run. A space is digits and
    // 'x', and EDGES a number, so file names are told apart from them.
    let space_like =
        |text: &str| !text.is_empty() && text.chars().all(|c| matches!(c, '0'..='9' | 'x' | 'X'));
    let number_like = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
    let creates = match positionals.as_slice() {
        [] | [_] => false,
        [first, second, rest @ ..] => space_like(first) || (rest.len() <= 1 && number_like(second)),
    };
    if (shard.is_some() || network.is_some()) && !creates {
        return Err("--shard and --network only apply when creating a file (try --help)".into());
    }
    if !options.setups.is_empty() && !creates {
        return Err(
            "--setup only applies when creating a file: a set-up changes the records the \
             model made, once (try --help)"
                .into(),
        );
    }

    let records = options.record.is_some() || options.record_outputs.is_some();
    let feeds = options.input.is_some() || records || options.record_nodes.is_some();
    if feeds && (creates || matches!(positionals.as_slice(), [] | ["info"])) {
        return Err(FEEDS_ONLY_WITH_TICKS.into());
    }
    if options.record_nodes.is_some() && !records {
        return Err(
            "--record-nodes needs --record FILE or --record-outputs FILE (try --help)".into(),
        );
    }
    if ticks.is_some() && (creates || positionals.is_empty()) {
        return Err("--ticks only applies when running an existing file (try --help)".into());
    }

    match positionals.as_slice() {
        [] => Ok(Command::Help),
        ["info"] if options.adapter.is_some() => {
            Err("--adapter only applies when running a job, not to info".into())
        }
        ["info"] if ticks.is_some() || options.model.is_some() => {
            Err("--ticks and --model only apply when running a job, not to info".into())
        }
        ["info"] => Ok(Command::Info),
        paths if !creates => Ok(Command::Process {
            paths: paths.iter().map(PathBuf::from).collect(),
            ticks: ticks.unwrap_or(1),
            options,
        }),
        [space, edges] | [space, edges, _] => {
            if options.allow_low_disk {
                return Err(
                    "--allow-low-disk only applies when overwriting a file in place".into(),
                );
            }
            let dimensions: Dimensions = space.parse().map_err(|err| format!("SPACE: {err}"))?;
            let shard = shard.unwrap_or(Shard::WHOLE);
            let edges = parse_count("EDGES", edges)?;
            let shape = Shape::try_new_shard(dimensions, edges, shard, 0)?;
            let out = match positionals.get(2) {
                Some(out) => PathBuf::from(out),
                None if shard == Shard::WHOLE => PathBuf::from(DEFAULT_OUT),
                None => PathBuf::from(format!("graph.{}of{}.bin", shard.index(), shard.count())),
            };
            Ok(Command::New {
                shape,
                network,
                out,
                options,
            })
        }
        _ => Err("expected SPACE EDGES [OUT], FILE…, info, key, or monitor (try --help)".into()),
    }
}

/// The value of the option `flag`, which may be given once and needs a value (`what`).
fn once<'a>(
    flag: &str,
    seen: bool,
    value: Option<&'a String>,
    what: &str,
) -> gpu::Result<&'a String> {
    if seen {
        return Err(format!("{flag} given more than once (try --help)").into());
    }
    value
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("{flag} needs a {what} (try --help)").into())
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
                network: None,
                out: PathBuf::from("graph.bin"),
                options: Options::default(),
            }
        );
    }

    #[test]
    fn parses_monitor_with_files_and_its_options() {
        assert_eq!(
            parse(&args(&["monitor"])).unwrap(),
            Command::Monitor {
                paths: vec![],
                port: 0,
                dev_origin: None,
                link: None,
            }
        );
        let got = parse(&args(&[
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
    fn parses_shards_and_networks() {
        let got = parse(&args(&[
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
        let error = |list: &[&str]| parse(&args(list)).unwrap_err().to_string();
        assert!(error(&["10", "2", "--shard", "4/4"]).contains("--shard: shard 4 of 4"));
        assert!(error(&["10", "2", "--shard", "half"]).contains("a shard is K/N"));
        assert!(error(&["10", "2", "--network", "xyz"]).contains("16 hex digits"));
        assert!(error(&["2", "1", "--shard", "0/3"]).contains("would be empty"));
        assert!(error(&["g.bin", "--shard", "0/2"]).contains("only apply when creating"));
        assert!(error(&["monitor", "--shard", "0/2"]).contains("monitor takes only"));
    }

    #[test]
    fn parses_keys_and_the_link_options_of_monitor() {
        assert_eq!(
            parse(&args(&["key", "new", "a.key"])).unwrap(),
            Command::Key {
                action: KeyAction::New,
                path: PathBuf::from("a.key"),
            }
        );
        assert_eq!(
            parse(&args(&["key", "show", "a.key"])).unwrap(),
            Command::Key {
                action: KeyAction::Show,
                path: PathBuf::from("a.key"),
            }
        );
        let got = parse(&args(&[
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
        let error = |list: &[&str]| parse(&args(list)).unwrap_err().to_string();
        assert!(error(&["key", "drop", "a.key"]).contains("key new FILE or key show FILE"));
        assert!(error(&["monitor", "--listen", "0.0.0.0:7701"]).contains("need --identity"));
        assert!(error(&["monitor", "--identity", "k", "--listen", "7701"]).contains("HOST:PORT"));
        assert!(error(&["monitor", "--identity", "k", "--name", "a b"]).contains("--name is made"));
        assert!(error(&["g.bin", "--identity", "k"]).contains("only apply to monitor"));
    }

    #[test]
    fn refuses_bad_monitor_options() {
        let error = |list: &[&str]| parse(&args(list)).unwrap_err().to_string();
        assert!(error(&["monitor", "--port"]).contains("--port needs"));
        assert!(error(&["monitor", "--port", "70000"]).contains("0 to 65535"));
        assert!(error(&["monitor", "--port", "1", "--port", "2"]).contains("more than once"));
        assert!(error(&["monitor", "--dev-origin", "localhost:3000"]).contains("needs a URL"));
        assert!(error(&["monitor", "a.bin", "--ram-budget", "1M"]).contains("monitor takes only"));
        assert!(error(&["a.bin", "--port", "7700"]).contains("only apply to monitor"));
        assert!(
            error(&["1000", "3", "--dev-origin", "http://x"]).contains("only apply to monitor")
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
    fn parses_process_with_allow_low_disk() {
        assert_eq!(
            parse(&args(&["g.bin", "--allow-low-disk"])).unwrap(),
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
    fn parses_set_up_files_in_their_order() {
        let Command::New { options, .. } = parse(&args(&[
            "10x10", "2", "g.bin", "--setup", "a.wesl", "--model", "m.wesl", "--setup", "b.wesl",
        ]))
        .unwrap() else {
            panic!("SPACE EDGES OUT creates a file");
        };
        assert_eq!(
            options.setups,
            [PathBuf::from("a.wesl"), PathBuf::from("b.wesl")]
        );
        let err = parse(&args(&["g.bin", "--setup", "a.wesl"])).unwrap_err();
        assert!(
            err.to_string().contains("only applies when creating"),
            "{err}"
        );
    }

    #[test]
    fn parses_ticks_and_model() {
        assert_eq!(
            parse(&args(&["g.bin", "--ticks", "250", "--model", "m.wesl"])).unwrap(),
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
            parse(&args(&["--model", "m.wesl", "10x10", "2"])).unwrap(),
            Command::New {
                shape: shape(&[10, 10], 2),
                network: None,
                out: PathBuf::from("graph.bin"),
                options: Options {
                    model: Some(PathBuf::from("m.wesl")),
                    ..Options::default()
                },
            }
        );
        assert_eq!(
            parse(&args(&["a.bin", "b.bin", "c.bin", "--ticks", "7"])).unwrap(),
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
            parse(&args(&["net.0of2.bin", "net.1of2.bin"])).unwrap(),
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
            assert!(parse(&args(bad)).is_err(), "{bad:?} should fail");
        }
    }

    #[test]
    fn parses_replicas_and_sync() {
        let replica = ReplicaOptions {
            manifest: PathBuf::from("run.manifest"),
            identity: PathBuf::from("0a.key"),
            listen: None,
        };
        let run = [
            "p0.bin",
            "--manifest",
            "run.manifest",
            "--identity",
            "0a.key",
        ];
        assert_eq!(
            parse(&args(&run)).expect("replica"),
            Command::Replica {
                path: PathBuf::from("p0.bin"),
                ticks: 1,
                options: Options::default(),
                replica: replica.clone(),
            }
        );
        let mut with = run.to_vec();
        with.extend([
            "--ticks",
            "50",
            "--listen",
            "0.0.0.0:7000",
            "--model",
            "m.wesl",
        ]);
        assert_eq!(
            parse(&args(&with)).expect("replica"),
            Command::Replica {
                path: PathBuf::from("p0.bin"),
                ticks: 50,
                options: Options {
                    model: Some(PathBuf::from("m.wesl")),
                    ..Options::default()
                },
                replica: ReplicaOptions {
                    listen: Some("0.0.0.0:7000".to_string()),
                    ..replica.clone()
                },
            }
        );
        let sync = [
            "sync",
            "p0.bin",
            "--manifest",
            "run.manifest",
            "--identity",
            "0a.key",
        ];
        assert_eq!(
            parse(&args(&sync)).expect("sync"),
            Command::Sync {
                path: PathBuf::from("p0.bin"),
                replica,
            }
        );

        let error = |list: &[&str]| parse(&args(list)).unwrap_err().to_string();
        assert!(error(&["p0.bin", "--manifest", "m"]).contains("needs --identity"));
        assert!(error(&["sync", "p0.bin"]).contains("sync needs --manifest"));
        let two = ["a.bin", "b.bin", "--manifest", "m", "--identity", "k"];
        assert!(error(&two).contains("the one shard file"));
        let ticks = [
            "sync",
            "a.bin",
            "--manifest",
            "m",
            "--identity",
            "k",
            "--ticks",
            "2",
        ];
        assert!(error(&ticks).contains("sync takes only"));
        let named = ["a.bin", "--manifest", "m", "--identity", "k", "--name", "x"];
        assert!(error(&named).contains("only apply to monitor"));
        assert!(error(&["a.bin", "--identity", "k"]).contains("to a replica"));
    }

    #[test]
    fn parses_inputs_and_recordings() {
        let command = parse(&args(&[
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

        let error = |list: &[&str]| parse(&args(list)).unwrap_err().to_string();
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
        let Ok(Command::Process { options, .. }) = parse(&args(&outputs)) else {
            panic!("not a run");
        };
        assert_eq!(options.record_outputs, Some(PathBuf::from("o.rec")));
        assert!(error(&["g.bin", "--record", "r", "--record-nodes", "4"]).contains("FIRST..END"));
        let replica = [
            "g.bin",
            "--manifest",
            "m",
            "--identity",
            "k",
            "--input",
            "i",
        ];
        // A replica takes them too.
        let Ok(Command::Replica { options, .. }) = parse(&args(&replica)) else {
            panic!("not a replica");
        };
        assert_eq!(options.input, Some(PathBuf::from("i")));
    }

    #[test]
    fn parses_digest() {
        assert_eq!(
            parse(&args(&["digest", "a.bin", "b.bin"])).unwrap(),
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
            assert!(parse(&args(bad)).is_err(), "{bad:?} should fail");
        }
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
            "SPACE: a space is sizes joined by 'x', one for each dimension, like 1000 or 64x64x16, \
             got 'x'"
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
                network: None,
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
                network: None,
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
