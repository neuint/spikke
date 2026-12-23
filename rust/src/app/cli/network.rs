//! The commands that take a network file: `create NETWORK [OUT]`, `run NETWORK [FILE]` and
//! `sync NETWORK [FILE]`, and which flags apply to each.

use std::path::PathBuf;

use crate::app::cli::command::Command;
use crate::app::cli::flags::Flags;
use crate::app::cli::job::{DELAY_ONLY_WITH_TICKS, FEEDS_ONLY_WITH_TICKS};
use crate::commands::replica::ReplicaOptions;
use crate::engine::network_file::Selection;
use crate::engine::options::Options;
use crate::platform::error;

impl<'a> Flags<'a> {
    /// `create NETWORK [OUT]`: the shard files the network file describes; `words` are those
    /// after `create`.
    pub(super) fn create(self, words: &[&str]) -> error::Result<Command> {
        let (network, out) = network_and(words, "create", "OUT, the one file to create")?;
        self.check_beside_a_network_file()?;
        self.check_create_flags()?;
        Ok(Command::Create {
            network,
            out,
            selection: Selection {
                shard: self.shard_number()?,
                replica: self.replica,
                identity: None,
            },
            options: self.options,
        })
    }

    /// `run NETWORK [FILE]`: this machine's replica of the run the network file describes.
    pub(super) fn run(self, words: &[&str]) -> error::Result<Command> {
        let (network, file) = network_and(words, "run", "FILE, this replica's shard file")?;
        self.check_beside_a_network_file()?;
        Ok(Command::Replica {
            ticks: self.ticks.unwrap_or(1),
            replica: ReplicaOptions {
                network,
                file,
                selection: self.selection()?,
                listen: self.listen,
            },
            options: self.options,
        })
    }

    /// `sync NETWORK [FILE]`: this machine's shard file brought to where its replicas are.
    pub(super) fn sync(self, words: &[&str]) -> error::Result<Command> {
        let (network, file) = network_and(words, "sync", "FILE, the shard file to bring up")?;
        let given = self.options != Options::default() || self.ticks.is_some();
        if given || self.network.is_some() || self.listen.is_some() || self.monitor_flags() {
            return Err("sync takes only --shard, --replica and --identity (try --help)".into());
        }
        Ok(Command::Sync {
            replica: ReplicaOptions {
                network,
                file,
                selection: self.selection()?,
                listen: None,
            },
        })
    }

    /// Which replica the command line says this machine is.
    fn selection(&self) -> error::Result<Selection> {
        Ok(Selection {
            shard: self.shard_number()?,
            replica: self.replica.clone(),
            identity: self.identity.clone(),
        })
    }

    /// Whether a flag that only the monitor takes was given.
    fn monitor_flags(&self) -> bool {
        let named = self.peers.is_some() || self.name.is_some();
        named || self.port.is_some() || self.dev_origin.is_some()
    }

    /// Refuses the flags that say what the network file says itself, and the monitor's.
    fn check_beside_a_network_file(&self) -> error::Result<()> {
        let options = &self.options;
        if options.model.is_some() || !options.setups.is_empty() || self.network.is_some() {
            return Err(
                "--model, --setup and --network don't apply beside a network file, which says \
                 them itself: its model, setup and network keys (try --help)"
                    .into(),
            );
        }
        if self.monitor_flags() {
            return Err(
                "--port, --dev-origin, --peers and --name only apply to monitor (try --help)"
                    .into(),
            );
        }
        Ok(())
    }

    /// Refuses the flags of a run: `create` makes the files and runs nothing.
    fn check_create_flags(&self) -> error::Result<()> {
        let options = &self.options;
        if self.ticks.is_some() {
            return Err(
                "--ticks only applies when running: create NETWORK makes the files (try --help)"
                    .into(),
            );
        }
        if options.allow_low_disk {
            return Err("--allow-low-disk only applies when overwriting a file in place".into());
        }
        if options.delay.is_some() {
            return Err(DELAY_ONLY_WITH_TICKS.into());
        }
        let records = options.record.is_some() || options.record_outputs.is_some();
        if options.input.is_some() || records || options.record_nodes.is_some() {
            return Err(FEEDS_ONLY_WITH_TICKS.into());
        }
        if self.identity.is_some() || self.listen.is_some() {
            return Err(
                "--identity and --listen apply to a replica that runs (spikke run NETWORK): say \
                 whose shard to create with --replica NAME or --shard K (try --help)"
                    .into(),
            );
        }
        Ok(())
    }

    /// `--shard K` beside a network file: only the shard's number, since the file knows how
    /// many shards there are.
    fn shard_number(&self) -> error::Result<Option<u32>> {
        let Some(written) = self.shard else {
            return Ok(None);
        };
        if written.contains('/') {
            return Err(format!(
                "--shard {written}: beside a network file --shard takes only the shard's \
                 number, like --shard 1: the file knows how many shards there are"
            )
            .into());
        }
        let number: u32 = written
            .parse()
            .map_err(|_| format!("--shard takes the number of a shard, from 0, got '{written}'"))?;
        Ok(Some(number))
    }
}

/// The network file and the one path that may follow it, of `command`; `second` says what that
/// path is.
fn network_and(
    words: &[&str],
    command: &str,
    second: &str,
) -> error::Result<(PathBuf, Option<PathBuf>)> {
    match words {
        [network] => Ok((PathBuf::from(network), None)),
        [network, path] => Ok((PathBuf::from(network), Some(PathBuf::from(path)))),
        _ => Err(format!(
            "{command} takes NETWORK, a network file, and at most {second} (try --help)"
        )
        .into()),
    }
}

#[cfg(test)]
mod tests;
