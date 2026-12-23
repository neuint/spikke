//! The first pass over the arguments: every flag with its value, each given once, and the
//! words that are neither.

use std::path::PathBuf;
use std::slice::Iter;

use crate::app::cli::values;
use crate::engine::options::Options;
use crate::engine::recorder;
use crate::platform::error;
use crate::platform::link;
use crate::platform::size;

/// What the arguments gave, before a command is chosen from them: every flag with its value,
/// and the words that are neither.
#[derive(Default)]
pub(super) struct Flags<'a> {
    pub(super) options: Options,
    seen_ram: bool,
    seen_gpu: bool,
    pub(super) port: Option<u16>,
    pub(super) dev_origin: Option<String>,
    /// `--shard` as written: `K/N` for a new file, `K` beside a network file.
    pub(super) shard: Option<&'a str>,
    pub(super) replica: Option<String>,
    pub(super) network: Option<u64>,
    pub(super) identity: Option<PathBuf>,
    pub(super) listen: Option<String>,
    pub(super) peers: Option<PathBuf>,
    pub(super) name: Option<String>,
    pub(super) ticks: Option<u64>,
    /// What is neither a flag nor a flag's value, in order.
    pub(super) positionals: Vec<&'a str>,
}

impl<'a> Flags<'a> {
    /// Reads `args`, each flag once and with its value. `None` when `--help` is among them.
    pub(super) fn read(args: &'a [String]) -> error::Result<Option<Flags<'a>>> {
        let mut flags = Flags::default();
        let mut rest = args.iter();
        while let Some(arg) = rest.next() {
            match arg.as_str() {
                "-h" | "--help" => return Ok(None),
                flag if flag.starts_with("--") => flags.take(arg, &mut rest)?,
                other => flags.positionals.push(other),
            }
        }
        Ok(Some(flags))
    }

    /// Takes the flag `arg` and its value, the next of `rest`.
    fn take(&mut self, arg: &'a str, rest: &mut Iter<'a, String>) -> error::Result<()> {
        let known = self.take_job_flag(arg, rest)?
            || self.take_feed_flag(arg, rest)?
            || self.take_link_flag(arg, rest)?;
        if known {
            Ok(())
        } else {
            Err(format!("unknown option '{arg}' (try --help)").into())
        }
    }

    /// The flags of a job, one that creates a file or runs ticks. `false` if `arg` isn't one.
    fn take_job_flag(&mut self, arg: &'a str, iter: &mut Iter<'a, String>) -> error::Result<bool> {
        let options = &mut self.options;
        match arg {
            "--ram-budget" | "--gpu-budget" => {
                let (seen, slot) = if arg == "--ram-budget" {
                    (&mut self.seen_ram, &mut options.ram_budget)
                } else {
                    (&mut self.seen_gpu, &mut options.gpu_budget)
                };
                if *seen {
                    return Err(format!("{arg} given more than once (try --help)").into());
                }
                *seen = true;
                let value = iter
                    .next()
                    .ok_or_else(|| format!("{arg} needs a SIZE (try --help)"))?;
                *slot = Some(size::parse(value).map_err(|err| format!("{arg}: {err}"))?);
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
                let value = values::once(arg, options.model.is_some(), iter.next(), "FILE")?;
                options.model = Some(PathBuf::from(value));
            }
            "--setup" => {
                let value = iter
                    .next()
                    .filter(|value| !value.trim().is_empty())
                    .ok_or("--setup needs a FILE (try --help)")?;
                options.setups.push(PathBuf::from(value));
            }
            "--ticks" => {
                let value = values::once(arg, self.ticks.is_some(), iter.next(), "NUMBER")?;
                self.ticks = Some(values::parse_count("--ticks", value)?);
            }
            "--delay" => {
                let given = options.delay.is_some();
                let value = values::once(arg, given, iter.next(), "number of MILLISECONDS")?;
                options.delay = Some(values::parse_milliseconds("--delay", value)?);
            }
            "--shard" => {
                let value = values::once(arg, self.shard.is_some(), iter.next(), "K/N")?;
                self.shard = Some(value.as_str());
            }
            "--network" => {
                let value = values::once(arg, self.network.is_some(), iter.next(), "ID")?;
                let id = u64::from_str_radix(value, 16)
                    .ok()
                    .filter(|_| value.len() <= 16);
                self.network = Some(id.ok_or_else(|| {
                    format!(
                        "--network is up to 16 hex digits, as printed at creation, got '{value}'"
                    )
                })?);
            }
            "--allow-low-disk" => {
                if options.allow_low_disk {
                    return Err("--allow-low-disk given more than once (try --help)".into());
                }
                options.allow_low_disk = true;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// The flags of what a run takes from outside and records. `false` if `arg` isn't one.
    fn take_feed_flag(&mut self, arg: &'a str, iter: &mut Iter<'a, String>) -> error::Result<bool> {
        let options = &mut self.options;
        match arg {
            "--input" => {
                let value = values::once(arg, options.input.is_some(), iter.next(), "FILE")?;
                options.input = Some(PathBuf::from(value));
            }
            "--record" => {
                let value = values::once(arg, options.record.is_some(), iter.next(), "FILE")?;
                options.record = Some(PathBuf::from(value));
            }
            "--record-outputs" => {
                let given = options.record_outputs.is_some();
                let value = values::once(arg, given, iter.next(), "FILE")?;
                options.record_outputs = Some(PathBuf::from(value));
            }
            "--record-nodes" => {
                let given = options.record_nodes.is_some();
                let value = values::once(arg, given, iter.next(), "FIRST..END")?;
                options.record_nodes = Some(recorder::parse_range(value)?);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// The flags of the monitor and of a replica: how this machine meets the others. `false` if
    /// `arg` isn't one.
    fn take_link_flag(&mut self, arg: &'a str, iter: &mut Iter<'a, String>) -> error::Result<bool> {
        match arg {
            "--port" => {
                if self.port.is_some() {
                    return Err("--port given more than once (try --help)".into());
                }
                let value = iter.next().ok_or("--port needs a NUMBER (try --help)")?;
                self.port = Some(value.parse::<u16>().map_err(|_| {
                    format!("--port must be a number from 0 to 65535, got '{value}'")
                })?);
            }
            "--dev-origin" => {
                if self.dev_origin.is_some() {
                    return Err("--dev-origin given more than once (try --help)".into());
                }
                let value = iter
                    .next()
                    .filter(|value| value.starts_with("http://") || value.starts_with("https://"))
                    .ok_or("--dev-origin needs a URL such as http://localhost:3000 (try --help)")?;
                self.dev_origin = Some(value.trim_end_matches('/').to_string());
            }
            "--manifest" => {
                return Err(
                    "--manifest is gone: a run is described by a network file, and a \
                    replica of it runs with spikke run NETWORK [--shard K | --replica NAME | \
                    --identity FILE] (try --help)"
                        .into(),
                );
            }
            "--identity" => {
                let value = values::once(arg, self.identity.is_some(), iter.next(), "FILE")?;
                self.identity = Some(PathBuf::from(value));
            }
            "--peers" => {
                let value = values::once(arg, self.peers.is_some(), iter.next(), "FILE")?;
                self.peers = Some(PathBuf::from(value));
            }
            "--listen" => {
                let value = values::once(arg, self.listen.is_some(), iter.next(), "ADDRESS")?;
                let has_port = value
                    .rsplit_once(':')
                    .is_some_and(|(host, port)| !host.is_empty() && port.parse::<u16>().is_ok());
                if !has_port {
                    return Err(
                        format!("--listen is HOST:PORT, like 0.0.0.0:7701, got '{value}'").into(),
                    );
                }
                self.listen = Some(value.clone());
            }
            "--replica" => {
                let value = values::once(arg, self.replica.is_some(), iter.next(), "NAME")?;
                if !link::is_name(value) {
                    return Err(format!(
                        "--replica is a replica's name in the network file, made of letters, \
                         digits, '.', '_' and '-', got '{value}'"
                    )
                    .into());
                }
                self.replica = Some(value.clone());
            }
            "--name" => {
                let value = values::once(arg, self.name.is_some(), iter.next(), "NAME")?;
                if !link::is_name(value) {
                    return Err(format!(
                        "--name is made of letters, digits, '.', '_' and '-', got '{value}'"
                    )
                    .into());
                }
                self.name = Some(value.clone());
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Whether a flag of a job was given: one that creates a file or runs ticks.
    pub(super) fn job_options_given(&self) -> bool {
        self.options != Options::default()
            || self.shard.is_some()
            || self.replica.is_some()
            || self.network.is_some()
            || self.ticks.is_some()
    }

    /// Whether a flag of the link between machines was given.
    pub(super) fn link_options_given(&self) -> bool {
        self.identity.is_some()
            || self.listen.is_some()
            || self.peers.is_some()
            || self.name.is_some()
    }
}
