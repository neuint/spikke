//! Going on with another manifest (`<manifest>.next`) from a tick every replica agreed on.

use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::commands::replica::main_thread::replica_run::{ReplicaRun, Stop};
use crate::commands::replica::shared::Members;
use crate::commands::replica::timing::REPORT_EVERY;
use crate::domain::events;
use crate::domain::manifest::{Manifest, NetworkFile, Replica};
use crate::domain::traffic::Kind;
use crate::platform::error;
use crate::platform::hash;
use crate::platform::link::Link;

impl ReplicaRun<'_> {
    /// The manifest the run goes on with, if the replica was given one it can follow: the
    /// file `<manifest>.next` beside the one it was started with. That file is the only way a
    /// run's replicas change: whoever can write it on this machine is who started the replica.
    /// A file this replica can't follow is refused with the reason, once.
    pub(super) fn next_manifest(&mut self, tick: u64) -> Option<Manifest> {
        let mut path = self.manifest_path.clone().into_os_string();
        path.push(".next");
        let path = PathBuf::from(path);
        let Ok(text) = fs::read_to_string(&path) else {
            self.shared().state().next = None;
            return None;
        };
        let shown = path.display();
        let current = self.shared().manifest();
        let checked = NetworkFile::parse(&text)
            .map_err(|e| e.to_string())
            .and_then(|file| {
                let next = file.manifest;
                let own = &self.shared().own;
                can_follow(&next, &current, own, tick, self.in_file).map(|()| next)
            });
        match checked {
            Ok(next) if next.hash() == current.hash() => {
                self.shared().state().next = None;
                None
            }
            Ok(next) => {
                let hash = hash::hex(&next.hash());
                self.shared().state().next = Some((hash, next.from));
                Some(next)
            }
            Err(reason) => {
                let hash = hash::sha256(&[text.as_bytes()]);
                if self.refused.replace(hash) != Some(hash) {
                    self.shared().tell(
                        events::Kind::Warning,
                        &format!(
                            "WARNING: {shown} is not taken as the run's next network file: {reason}"
                        ),
                    );
                }
                self.shared().state().next = None;
                None
            }
        }
    }

    /// The run goes on with `next` from tick `tick`, which this replica is about to start.
    /// First every replica that is in both manifests must hold `next` too: until then this
    /// one starts no tick, so that no tick is computed under two manifests. Then the manifest
    /// and the link are replaced; a replica that `next` doesn't list ends its run here.
    pub(super) fn change_manifest(&mut self, next: Manifest, tick: u64) -> error::Result<()> {
        self.set_phase("changing the network file");
        let hash = hash::hex(&next.hash());
        let current = self.shared().manifest();
        let own = self.shared().own.clone();
        let staying: Vec<String> = current
            .replicas
            .iter()
            .filter(|replica| replica.name != own.name)
            .filter(|replica| next.replica_with(&replica.key).is_some())
            .map(|replica| replica.name.clone())
            .collect();
        let mut reported = Instant::now();
        loop {
            self.check()?;
            if self.interrupt.is_set() && !self.stop_requested {
                self.request_stop(Stop::CtrlC);
            }
            // A stop that was agreed on, or another file in the place of this one: back to
            // the loop that decides what comes next.
            let still = self.next_manifest(tick).map(|next| next.hash());
            if self.is_stopping() || still != Some(next.hash()) {
                return Ok(());
            }
            let mut waiting: Vec<&str> = Vec::new();
            for peer in &staying {
                let status: Option<Value> = self
                    .client
                    .ask(peer, Kind::Status, "/replica/status")
                    .and_then(|answer| serde_json::from_slice(&answer.body).ok());
                let holds = status.is_some_and(|status| {
                    let held = [status["manifest"].as_str(), status["next"].as_str()];
                    held.contains(&Some(hash.as_str()))
                });
                if !holds {
                    waiting.push(peer);
                }
            }
            if waiting.is_empty() {
                break;
            }
            if reported.elapsed() > REPORT_EVERY {
                eprintln!(
                    "waiting for replica(s) {} to be given the network file that holds from tick {} \
                     ({})",
                    waiting.join(", "),
                    next.from,
                    &hash[..12]
                );
                reported = Instant::now();
            }
            thread::sleep(Duration::from_millis(100));
        }
        if next.replica_with(&own.key).is_none() {
            self.shared().tell(
                events::Kind::Members,
                &format!(
                    "the network file that holds from tick {tick} doesn't list this replica: it leaves \
                 the run"
                ),
            );
            let mut state = self.shared().state();
            state.end = Some(tick);
            state.next = None;
            return Ok(());
        }
        let peers = next.peers_of(&own.name);
        let link = Link::try_new(self.identity, peers.clone())?;
        // Queues, and so threads, for the replicas that are new; those that left lose theirs.
        self.senders
            .retain(|(name, _)| peers.iter().any(|peer| peer.name == *name));
        for peer in &peers {
            if self.senders.iter().any(|(name, _)| *name == peer.name) {
                continue;
            }
            let (sender, queue) = mpsc::channel::<Arc<Vec<u8>>>();
            let _ = self.pushers.send((peer.name.clone(), queue));
            self.senders.push((peer.name.clone(), sender));
        }
        let replicas = next.replicas.len();
        let members = Arc::new(Members::new(next, link, Some(current)));
        *self
            .shared()
            .members
            .write()
            .unwrap_or_else(PoisonError::into_inner) = members;
        self.shared().state().next = None;
        self.client.down.clear();
        self.balance.start_over();
        self.shared().tell(
            events::Kind::Members,
            &format!(
                "from tick {tick} the run goes on with the network file {}: {replicas} replica(s)",
                &hash[..12]
            ),
        );
        Ok(())
    }
}

/// Whether a replica that runs by `current` as `own`, and is about to start tick `tick`, can
/// go on with `next`: the reason if it can't.
fn can_follow(
    next: &Manifest,
    current: &Manifest,
    own: &Replica,
    tick: u64,
    in_file: bool,
) -> Result<(), String> {
    if next.hash() == current.hash() {
        return Ok(());
    }
    if !next.same_network(current) {
        return Err(format!(
            "it is of {}, and the run of {}: a run keeps its network, its space, its edges and \
             the neurons of every shard",
            network_of(next),
            network_of(current)
        ));
    }
    if next.from == 0 {
        return Err("it has no 'from', the tick it holds from".to_string());
    }
    if next.from < tick {
        return Err(format!(
            "it holds from tick {}, and this replica is at tick {tick} already: give every \
             replica one with a later tick",
            next.from
        ));
    }
    if let Some(listed) = next.replica_with(&own.key)
        && listed != own
    {
        return Err(format!(
            "it lists this replica as '{}' of shard {} at {}: a replica keeps its name, shard \
             and address while it runs",
            listed.name, listed.shard, listed.address
        ));
    }
    if in_file && next.retries > 0 {
        return Err("it sets retries, which a replica in the file tier can't follow".to_string());
    }
    Ok(())
}

/// The network `manifest` describes, in a line: what `can_follow` compares.
fn network_of(manifest: &Manifest) -> String {
    let sizes: Vec<String> = manifest
        .ranges()
        .iter()
        .map(|range| (range.end - range.start).to_string())
        .collect();
    format!(
        "network {:016x}, a {} space with {} edge(s) per neuron in shards of {} neurons",
        manifest.network,
        manifest.dimensions,
        manifest.edges_per_node,
        sizes.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_next_manifest_is_followed_only_when_it_fits_the_run() {
        let key = |k: u8| format!("ed25519:{}", hash::hex(&[k; 32]));
        let replica = |name: &str, shard: u32, address: &str, k: u8| {
            let key = key(k);
            format!(
                "  - {{name: {name}, shard: {shard}, address: \"{address}\", key: \"{key}\"}}\n"
            )
        };
        let text = |settings: &str, replicas: &str| {
            format!(
                "network: abc\nspace: 4x4\nedges: 1\nshards: 2\n{settings}replicas:\n{replicas}"
            )
        };
        let read = |text: String| NetworkFile::parse(&text).expect("a network file").manifest;
        let both = format!(
            "{}{}",
            replica("0a", 0, "a:1", 1),
            replica("1a", 1, "a:2", 2)
        );
        let current = read(text("", &both));
        let own = current.replica_named("0a").expect("0a").clone();
        let added = format!("{both}{}", replica("0b", 0, "a:3", 3));
        let added = read(text("from: 50\n", &added));
        assert_eq!(can_follow(&added, &current, &own, 50, false), Ok(()));
        assert_eq!(can_follow(&current, &current, &own, 50, false), Ok(()));
        let refused = |next: &Manifest, tick: u64, in_file: bool| {
            can_follow(next, &current, &own, tick, in_file).unwrap_err()
        };
        assert!(refused(&added, 51, false).contains("at tick 51 already"));
        let unset = read(text("checkpoint: 3\n", &both));
        assert!(refused(&unset, 5, false).contains("no 'from'"));
        let retried = read(text("from: 9\nretries: 1\n", &both));
        assert!(refused(&retried, 5, true).contains("file tier"));
        let next = text("from: 9\n", &both);
        let moved = read(next.replace("a:1", "b:1"));
        assert!(refused(&moved, 5, false).contains("keeps its name, shard and address"));
        assert!(refused(&read(next.replace("abc", "abd")), 5, false).contains("of network"));
        // The same network split another way, or laid out in another space, is another run.
        let resized = read(next.replace("shards: 2", "shards: [{neurons: 9}, {}]"));
        assert!(refused(&resized, 5, false).contains("shards of 9, 7 neurons"));
        assert!(refused(&read(next.replace("4x4", "2x8")), 5, false).contains("a 2x8 space"));
        assert!(refused(&read(next.replace("edges: 1", "edges: 2")), 5, false).contains("2 edge"));
        // A manifest without this replica is followed: the replica leaves.
        let without = format!(
            "{}{}",
            replica("0b", 0, "a:3", 3),
            replica("1a", 1, "a:2", 2)
        );
        let without = read(text("from: 9\n", &without));
        assert_eq!(can_follow(&without, &current, &own, 5, false), Ok(()));
    }
}
