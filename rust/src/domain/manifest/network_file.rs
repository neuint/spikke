//! The network file: one YAML file, the same on every machine of a run, that says what the
//! network is (its space, its edges, the nodes of every shard) and how it is run (the
//! replicas of every shard and how many of them must agree).

use std::ops::Range;
use std::time::Duration;

use crate::domain::format::Dimensions;
use crate::domain::manifest::live_io::{self, LiveIo};
use crate::domain::manifest::members::Manifest;
use crate::domain::manifest::own::Own;
use crate::domain::manifest::reading;
use crate::domain::manifest::replicas;
use crate::domain::manifest::shards;
use crate::domain::manifest::yaml::{self, Entry};
use crate::platform::error;

/// The keys of a network file.
const KEYS: [&str; 16] = [
    "network",
    "space",
    "edges",
    "shards",
    "model",
    "setup",
    "quorum",
    "checkpoint",
    "retries",
    "log",
    "from",
    "replicas",
    "inputs",
    "outputs",
    "socket",
    "delay",
];

/// The most `retries` a file can ask for: a fault that comes back this often isn't one a new
/// computation clears.
const MAX_RETRIES: u32 = 8;

/// The `log` of a file that sets none, and the longest it can ask for.
const DEFAULT_LOG: u64 = 4;

const MAX_LOG: u64 = 1 << 20;

/// A network file once read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkFile {
    /// The network and its run: what every replica must agree on.
    pub manifest: Manifest,
    /// The model's WESL file, a path from the folder of the network file; `None` is the
    /// built-in model. The shard files hold the hash of the model that made them, so this is
    /// each machine's own.
    pub model: Option<String>,
    /// The set-up files, in the order they are applied to a new file: paths like `model`.
    pub setups: Vec<String>,
    /// The nodes a run of one process takes signals into and sends the outputs of, and
    /// where its socket listens; `None` when the file names none. Not in the manifest's hash:
    /// a file that lists replicas has none.
    pub live: Option<LiveIo>,
    /// How long a run waits before every tick (`delay`, in milliseconds), if the file says. A
    /// machine's flag wins over it, so it is no part of the manifest's hash.
    pub delay: Option<Duration>,
    /// What each replica says of its own machine, in the order of `manifest.replicas`.
    owns: Vec<Own>,
}

impl NetworkFile {
    /// Reads `text`, and refuses a file that describes no network or a run that can't be: the
    /// shards cover the space, each with at least one node; when replicas are listed, every
    /// shard has one, a quorum asks for no more replicas than its shard has, and names,
    /// addresses and keys appear once. Every refusal of a value names its line.
    pub fn parse(text: &str) -> error::Result<NetworkFile> {
        let root = yaml::parse(text)?;
        let entries = reading::entries(&root, "a network file", &KEYS)?;
        let dimensions = space(entries)?;
        let edges_per_node = edges(entries)?;
        let Split {
            ranges,
            own_quorums,
        } = split(entries, dimensions.node_count())?;
        let network = match reading::find(entries, "network") {
            Some(entry) => reading::network_id(entry)?,
            None => shards::derived_network(dimensions, edges_per_node, &ranges),
        };
        let listed = replicas::listed(entries, ranges.len() as u32)?;
        let quorums = replicas::quorums(entries, &own_quorums, &listed.replicas)?;
        let live = live_io::read(
            entries,
            dimensions.node_count(),
            !listed.replicas.is_empty(),
        )?;
        let retries_allowed = format!("a number from 0 to {MAX_RETRIES}");
        let log_allowed = format!("a number of ticks from 1 to {MAX_LOG}");
        let manifest = Manifest {
            network,
            dimensions,
            edges_per_node,
            ranges,
            checkpoint: setting(entries, "checkpoint", "a number of ticks", |_: u64| true)?
                .unwrap_or(0),
            retries: setting(entries, "retries", &retries_allowed, |times: u32| {
                times <= MAX_RETRIES
            })?
            .unwrap_or(0),
            log: setting(entries, "log", &log_allowed, |ticks: u64| {
                (1..=MAX_LOG).contains(&ticks)
            })?
            .unwrap_or(DEFAULT_LOG),
            from: setting(entries, "from", "a tick count from 1", |tick: u64| tick > 0)?
                .unwrap_or(0),
            replicas: listed.replicas,
            quorums,
        };
        // Every shard's file must be one this build can make: its length and its edges'
        // indices fit in 64 bits.
        for shard in 0..manifest.shards() {
            manifest
                .shape(shard)
                .map_err(|e| format!("shard {shard} of the network file: {e}"))?;
        }
        Ok(NetworkFile {
            manifest,
            model: reading::find(entries, "model")
                .map(|entry| reading::filled(entry).map(str::to_string))
                .transpose()?,
            setups: reading::find(entries, "setup")
                .map(reading::files)
                .transpose()?
                .unwrap_or_default(),
            live,
            delay: setting(entries, "delay", "a number of milliseconds", |_: u64| true)?
                .map(Duration::from_millis),
            owns: listed.owns,
        })
    }

    /// What the replica named `replica` says of its own machine, if the file lists it.
    #[must_use]
    pub fn own(&self, replica: &str) -> Option<&Own> {
        let at = self
            .manifest
            .replicas
            .iter()
            .position(|listed| listed.name == replica)?;
        self.owns.get(at)
    }
}

/// The number under `key`, if the file sets it.
fn setting<T: std::str::FromStr + Copy>(
    entries: &[Entry],
    key: &str,
    takes: &str,
    allowed: impl Fn(T) -> bool,
) -> error::Result<Option<T>> {
    reading::find(entries, key)
        .map(|entry| reading::number(entry, takes, allowed))
        .transpose()
}

fn space(entries: &[Entry]) -> error::Result<Dimensions> {
    let entry = reading::find(entries, "space")
        .ok_or("the network file gives no space, like 'space: 64x64x16'")?;
    let dimensions: Dimensions = reading::text(entry)?
        .parse()
        .map_err(|e| format!("line {}: {e}", entry.line))?;
    Ok(dimensions)
}

fn edges(entries: &[Entry]) -> error::Result<u64> {
    let entry = reading::find(entries, "edges")
        .ok_or("the network file gives no edges per node, like 'edges: 3'")?;
    let takes = "a number of edges per node from 1";
    reading::number(entry, takes, |edges: u64| edges > 0)
}

/// What `shards` says of a network.
struct Split {
    /// The nodes of every shard.
    ranges: Vec<Range<u64>>,
    /// The quorum of each shard that sets its own.
    own_quorums: Vec<Option<u32>>,
}

/// The shards of a space of `total` nodes: one when the file has no `shards`.
fn split(entries: &[Entry], total: u64) -> error::Result<Split> {
    let Some(entry) = reading::find(entries, "shards") else {
        return Ok(Split {
            ranges: shards::ranges(total, &[None])?,
            own_quorums: vec![None],
        });
    };
    let written = reading::shards(entry)?;
    let sizes: Vec<Option<u64>> = written.iter().map(|shard| shard.nodes).collect();
    let ranges = shards::ranges(total, &sizes).map_err(|e| format!("line {}: {e}", entry.line))?;
    Ok(Split {
        ranges,
        own_quorums: written.iter().map(|shard| shard.quorum).collect(),
    })
}

#[cfg(test)]
mod refusal_tests;
#[cfg(test)]
mod tests;
