//! The state of one monitor: the files it shows, the token, and this machine among its peers.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::commands::monitor::peers::Peers;

/// A graph file the monitor shows, under the name the web application asks for it by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MonitoredFile {
    pub(super) name: String,
    pub(super) path: PathBuf,
}

/// This machine among its peers.
pub(super) struct Machine {
    /// What this machine's own files are listed under.
    name: String,
    /// Its public key, as text.
    pub(super) key: String,
    pub(super) peers: Box<dyn Peers>,
}

/// The state of one monitor: the files, the token, and who may ask.
pub struct Monitor {
    pub(super) files: Vec<MonitoredFile>,
    pub(super) token: String,
    pub(super) port: u16,
    pub(super) dev_origin: Option<String>,
    pub(super) machine: Option<Machine>,
    /// How many requests are waiting for events right now.
    pub(super) waiting: AtomicUsize,
    /// Raised when the monitor ends: nothing waits any longer.
    pub(super) stopping: AtomicBool,
}

/// What this machine's files are listed under when it has no peers.
const LOCAL_NAME: &str = "local";

impl Monitor {
    /// A monitor for `paths`, listening on `port` of the loopback address. Requests under `/api/`
    /// must carry `token`. `dev_origin` is one more origin (the web development server) whose
    /// pages may read the answers.
    ///
    /// A file is named by its file name, or by its whole path when two files share a name.
    #[must_use]
    pub fn new(paths: &[PathBuf], token: String, port: u16, dev_origin: Option<String>) -> Monitor {
        let mut files: Vec<MonitoredFile> = Vec::new();
        for path in paths {
            let name = path.file_name();
            let shared = paths
                .iter()
                .filter(|other| other.file_name() == name)
                .count()
                > 1;
            let name = match name {
                Some(name) if !shared => name.to_string_lossy().into_owned(),
                _ => path.display().to_string(),
            };
            files.push(MonitoredFile {
                name,
                path: path.clone(),
            });
        }
        Monitor {
            files,
            token,
            port,
            dev_origin,
            machine: None,
            waiting: AtomicUsize::new(0),
            stopping: AtomicBool::new(false),
        }
    }

    /// The same monitor as one machine among `peers`: it is called `name`, proves `key`, lists
    /// the peers' files next to its own and passes on requests for them.
    #[must_use]
    pub fn with_peers(mut self, name: String, key: String, peers: Box<dyn Peers>) -> Monitor {
        self.machine = Some(Machine { name, key, peers });
        self
    }

    pub(super) fn name(&self) -> &str {
        self.machine
            .as_ref()
            .map_or(LOCAL_NAME, |machine| machine.name.as_str())
    }

    /// Ends every wait: the monitor is stopping.
    pub fn stop(&self) {
        self.stopping.store(true, Ordering::SeqCst);
    }

    /// The address to open in a browser, token included.
    #[must_use]
    pub fn link(&self) -> String {
        format!("http://127.0.0.1:{}/?token={}", self.port, self.token)
    }
}

#[cfg(test)]
mod tests {

    use crate::commands::monitor::testing;

    #[test]
    fn link_carries_port_and_token() {
        assert_eq!(
            testing::monitor(&[]).link(),
            "http://127.0.0.1:7700/?token=secret"
        );
    }
}
