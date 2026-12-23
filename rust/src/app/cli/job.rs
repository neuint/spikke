//! The commands that create a file or run ticks of existing ones, and which flags apply to
//! each.

use std::path::PathBuf;

use crate::app::cli::command::Command;
use crate::app::cli::flags::Flags;
use crate::app::cli::values;
use crate::domain::format::{Dimensions, Shape, Shard};
use crate::platform::error;

/// Output file used by the `SPACE EDGES` form when no path is given.
const DEFAULT_OUT: &str = "graph.bin";

pub(super) const DELAY_ONLY_WITH_TICKS: &str =
    "--delay only applies when ticks run: it is the wait before every tick (try --help)";

pub(super) const FEEDS_ONLY_WITH_TICKS: &str = "--input, --record, --record-outputs and --record-nodes only \
    apply when ticks of existing files run, not to a new file (try --help)";

impl<'a> Flags<'a> {
    /// A job: `SPACE EDGES [OUT]` creates a file, anything else names files to run; and `info`,
    /// and nothing at all.
    pub(super) fn job(self) -> error::Result<Command> {
        let words = self.positionals.clone();
        let creates = creates(&words);
        self.check_job_flags(creates)?;
        match words.as_slice() {
            [] => Ok(Command::Help),
            ["info"] if self.options.adapter.is_some() => {
                Err("--adapter only applies when running a job, not to info".into())
            }
            ["info"] if self.ticks.is_some() || self.options.model.is_some() => {
                Err("--ticks and --model only apply when running a job, not to info".into())
            }
            ["info"] => Ok(Command::Info),
            paths if !creates => Ok(Command::Process {
                paths: paths.iter().map(PathBuf::from).collect(),
                ticks: self.ticks.unwrap_or(1),
                options: self.options,
            }),
            [space, edges] | [space, edges, _] => {
                self.new_file(space, edges, words.get(2).copied())
            }
            _ => Err(
                "expected SPACE EDGES [OUT], create NETWORK, run NETWORK, FILE…, info, key, \
                 or monitor (try --help)"
                    .into(),
            ),
        }
    }

    /// Refuses the flags that don't apply to the job the words name: one that creates a file
    /// (`creates`) or one that runs ticks.
    fn check_job_flags(&self, creates: bool) -> error::Result<()> {
        let options = &self.options;
        if (self.shard.is_some() || self.network.is_some()) && !creates {
            return Err(
                "--shard and --network only apply when creating a file (try --help)".into(),
            );
        }
        if self.replica.is_some() {
            return Err(
                "--replica names a replica of a network file: it applies to create, run and \
                 sync NETWORK (try --help)"
                    .into(),
            );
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
        if feeds && (creates || matches!(self.positionals.as_slice(), [] | ["info"])) {
            return Err(FEEDS_ONLY_WITH_TICKS.into());
        }
        if options.record_nodes.is_some() && !records {
            return Err(
                "--record-nodes needs --record FILE or --record-outputs FILE (try --help)".into(),
            );
        }
        if self.ticks.is_some() && (creates || self.positionals.is_empty()) {
            return Err("--ticks only applies when running an existing file (try --help)".into());
        }
        if options.delay.is_some()
            && (creates || matches!(self.positionals.as_slice(), [] | ["info"]))
        {
            return Err(DELAY_ONLY_WITH_TICKS.into());
        }
        Ok(())
    }

    /// `SPACE EDGES [OUT]`: a new file.
    fn new_file(self, space: &str, edges: &str, out: Option<&str>) -> error::Result<Command> {
        if self.options.allow_low_disk {
            return Err("--allow-low-disk only applies when overwriting a file in place".into());
        }
        let dimensions: Dimensions = space.parse().map_err(|err| format!("SPACE: {err}"))?;
        let shard: Shard = match self.shard {
            Some(written) => written.parse().map_err(|err| format!("--shard: {err}"))?,
            None => Shard::WHOLE,
        };
        let edges = values::parse_count("EDGES", edges)?;
        let shape = Shape::try_new_shard(dimensions, edges, shard, 0)?;
        let out = match out {
            Some(out) => PathBuf::from(out),
            None if shard == Shard::WHOLE => PathBuf::from(DEFAULT_OUT),
            None => PathBuf::from(format!("graph.{}of{}.bin", shard.index(), shard.count())),
        };
        Ok(Command::New {
            shape,
            network: self.network,
            out,
            options: self.options,
        })
    }
}

/// Whether the words are `SPACE EDGES [OUT]`, which creates a file: anything else names files
/// to run. A space is digits and 'x', and EDGES a number, so file names are told apart from
/// them.
fn creates(words: &[&str]) -> bool {
    let space_like =
        |text: &str| !text.is_empty() && text.chars().all(|c| matches!(c, '0'..='9' | 'x' | 'X'));
    let number_like = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
    match words {
        [] | [_] => false,
        [first, second, rest @ ..] => space_like(first) || (rest.len() <= 1 && number_like(second)),
    }
}

#[cfg(test)]
mod create_tests;

#[cfg(test)]
mod run_tests;
