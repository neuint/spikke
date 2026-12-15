//! From the arguments to a [`Command`]: the flags are read first, then the words that are
//! left say which command it is.

use std::path::PathBuf;

use crate::app::cli::command::Command;
use crate::app::cli::flags::Flags;
use crate::commands::key::KeyAction;
use crate::commands::monitor::LinkOptions;
use crate::platform::error;

/// Parses the arguments after the program name. Flags may appear anywhere.
pub fn parse(args: &[String]) -> error::Result<Command> {
    match Flags::read(args)? {
        Some(flags) => flags.into_command(),
        None => Ok(Command::Help),
    }
}

impl<'a> Flags<'a> {
    /// The command the arguments ask for: `monitor`, `create`, `run` or `sync` with a network
    /// file, `digest`, `key`, or a job.
    fn into_command(self) -> error::Result<Command> {
        let words = self.positionals.clone();
        if let ["monitor", paths @ ..] = words.as_slice() {
            return self.monitor(paths);
        }
        match words.as_slice() {
            ["create", rest @ ..] => return self.create(rest),
            ["run", rest @ ..] => return self.run(rest),
            ["sync", rest @ ..] => return self.sync(rest),
            _ => {}
        }
        if self.port.is_some() || self.dev_origin.is_some() || self.link_options_given() {
            return Err(
                "--port, --dev-origin, --peers and --name only apply to monitor, --identity and \
                 --listen to monitor and to a replica (spikke run NETWORK) (try --help)"
                    .into(),
            );
        }
        match words.as_slice() {
            ["digest", paths @ ..] => self.digest(paths),
            ["key", action, path] => self.key(action, path),
            _ => self.job(),
        }
    }

    /// `monitor PATH…`.
    fn monitor(self, paths: &[&str]) -> error::Result<Command> {
        if self.job_options_given() {
            return Err(
                "monitor takes only --port, --dev-origin, --identity, --listen, --peers \
                        and --name (try --help)"
                    .into(),
            );
        }
        let link_options_given = self.link_options_given();
        let link = match self.identity {
            Some(identity) => Some(LinkOptions {
                identity,
                listen: self.listen,
                peers: self.peers,
                name: self.name,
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
        Ok(Command::Monitor {
            paths: paths.iter().map(PathBuf::from).collect(),
            port: self.port.unwrap_or(0),
            dev_origin: self.dev_origin,
            link,
        })
    }

    /// `digest PATH…`.
    fn digest(self, paths: &[&str]) -> error::Result<Command> {
        if self.job_options_given() {
            return Err("digest takes no options (try --help)".into());
        }
        if paths.is_empty() {
            return Err("digest needs the file of a network, or all its parts (try --help)".into());
        }
        Ok(Command::Digest {
            paths: paths.iter().map(PathBuf::from).collect(),
        })
    }

    /// `key new FILE` or `key show FILE`.
    fn key(self, action: &str, path: &str) -> error::Result<Command> {
        let action = match action {
            "new" => KeyAction::New,
            "show" => KeyAction::Show,
            _ => return Err("expected key new FILE or key show FILE (try --help)".into()),
        };
        if self.job_options_given() {
            return Err("key takes no options (try --help)".into());
        }
        Ok(Command::Key {
            action,
            path: PathBuf::from(path),
        })
    }
}

#[cfg(test)]
mod tests;
