//! The manifest of a run: which replicas compute which shard of a network, where they listen,
//! which keys they prove, and how many of them must agree on a tick.
//!
//! Every replica of a run is started with the same file; its hash goes with every status, so
//! replicas with different manifests refuse each other. One entry per line, `#` starts a
//! comment:
//!
//! ```text
//! network 0000000000000abc      # the network id of the shard files
//! quorum 2                      # equal results that commit a tick; 1 if left out
//! checkpoint 1000               # ticks between writes of the files; only at the end if left out
//! log 100                       # ticks whose votes and signals stay for replicas that are behind; 4 if left out
//! from 5000                     # only in a manifest that takes over a run under way: the tick it holds from
//! retries 1                     # times a tick without a quorum is computed again; 0 if left out
//! replica 0a 0 fra.example.net:7000 ed25519:…    # NAME SHARD ADDRESS KEY
//! replica 0b 0 iad.example.net:7000 ed25519:…
//! replica 1a 1 fra.example.net:7001 ed25519:…
//! shard 1 quorum 1              # a quorum of its own for one shard
//! ```

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::digest::{self, Hash};
use crate::gpu;
use crate::identity::PublicKey;
use crate::link::{self, Peer};
use crate::vote::Rule;

/// The most `retries` a manifest can ask for: a fault that comes back this often isn't one a
/// new computation clears.
const MAX_RETRIES: u32 = 8;

/// The `log` of a manifest that sets none, and the longest it can ask for.
const DEFAULT_LOG: u64 = 4;
const MAX_LOG: u64 = 1 << 20;

/// One replica of the run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replica {
    /// What the run calls it.
    pub name: String,
    /// The shard it computes.
    pub shard: u32,
    /// `host:port` it listens on.
    pub address: String,
    /// The key it proves and signs its votes with.
    pub key: PublicKey,
}

/// A parsed manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// The id of the network the run computes.
    pub network: u64,
    /// Ticks between two writes of the files; 0 writes them only when the run ends.
    pub checkpoint: u64,
    /// Times a tick whose votes can't give a quorum is computed again by every replica of its
    /// shard; 0 = never, the run stops.
    pub retries: u32,
    /// Ticks whose votes and signals between shards every replica keeps after it completed
    /// them: what a replica that is behind computes the ticks it missed from.
    pub log: u64,
    /// The tick count this manifest holds from, when it takes over a run that another manifest
    /// started (see `replica.rs`); 0 for the manifest a run starts with.
    pub from: u64,
    /// Every replica, in the order of shard and then name.
    pub replicas: Vec<Replica>,
    /// The quorum of each shard: `quorums[k]` equal votes commit a tick of shard `k`.
    quorums: Vec<u32>,
}

impl Manifest {
    /// Parses `text`. Every shard `0..K` must have a replica, a quorum can't ask for more
    /// replicas than its shard has, and names, addresses and keys appear once.
    pub fn parse(text: &str) -> gpu::Result<Manifest> {
        let mut network: Option<u64> = None;
        let mut quorum: Option<u32> = None;
        let mut checkpoint: Option<u64> = None;
        let mut retries: Option<u32> = None;
        let mut log: Option<u64> = None;
        let mut from: Option<u64> = None;
        let mut replicas: Vec<Replica> = Vec::new();
        let mut own_quorums: BTreeMap<u32, u32> = BTreeMap::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let place = format!("line {}", number + 1);
            let twice = |what: &str| format!("{place}: {what} is given twice");
            let words: Vec<&str> = line.split_whitespace().collect();
            match words.as_slice() {
                ["network", id] => {
                    let id = u64::from_str_radix(id, 16)
                        .map_err(|_| format!("{place}: a network id is hex digits, got '{id}'"))?;
                    if network.replace(id).is_some() {
                        return Err(twice("the network").into());
                    }
                }
                ["quorum", count] => {
                    if quorum.replace(positive(count, &place)?).is_some() {
                        return Err(twice("the quorum").into());
                    }
                }
                ["checkpoint", ticks] => {
                    let ticks: u64 = ticks.parse().map_err(|_| {
                        format!("{place}: checkpoint takes a number of ticks, got '{ticks}'")
                    })?;
                    if checkpoint.replace(ticks).is_some() {
                        return Err(twice("the checkpoint").into());
                    }
                }
                ["from", tick] => {
                    let tick: u64 =
                        tick.parse().ok().filter(|&tick| tick > 0).ok_or_else(|| {
                            format!("{place}: from takes a tick count from 1, got '{tick}'")
                        })?;
                    if from.replace(tick).is_some() {
                        return Err(twice("the tick it holds from").into());
                    }
                }
                ["log", ticks] => {
                    let ticks: u64 = ticks
                        .parse()
                        .ok()
                        .filter(|ticks| (1..=MAX_LOG).contains(ticks))
                        .ok_or_else(|| {
                            format!(
                                "{place}: log takes a number of ticks from 1 to {MAX_LOG}, got \
                                 '{ticks}'"
                            )
                        })?;
                    if log.replace(ticks).is_some() {
                        return Err(twice("the log").into());
                    }
                }
                ["retries", times] => {
                    let times: u32 = times
                        .parse()
                        .ok()
                        .filter(|&times| times <= MAX_RETRIES)
                        .ok_or_else(|| {
                            format!(
                                "{place}: retries takes a number from 0 to {MAX_RETRIES}, got \
                                 '{times}'"
                            )
                        })?;
                    if retries.replace(times).is_some() {
                        return Err(twice("the retries").into());
                    }
                }
                ["shard", shard, "quorum", count] => {
                    let shard: u32 = shard
                        .parse()
                        .map_err(|_| format!("{place}: a shard is a number, got '{shard}'"))?;
                    if own_quorums
                        .insert(shard, positive(count, &place)?)
                        .is_some()
                    {
                        return Err(twice(&format!("the quorum of shard {shard}")).into());
                    }
                }
                ["replica", name, shard, address, key] => {
                    // The same rules as a line of a peers file.
                    let peer = link::parse_peers(&format!("{name} {address} {key}"))
                        .map_err(|e| format!("{place}: {}", strip_line(&e.to_string())))?
                        .remove(0);
                    let shard: u32 = shard
                        .parse()
                        .map_err(|_| format!("{place}: a shard is a number, got '{shard}'"))?;
                    for other in &replicas {
                        let same = if other.name == peer.name {
                            "name"
                        } else if other.address == peer.address {
                            "address"
                        } else if other.key == peer.key {
                            "key"
                        } else {
                            continue;
                        };
                        return Err(format!(
                            "{place}: replica '{}' has the {same} of '{}'",
                            peer.name, other.name
                        )
                        .into());
                    }
                    replicas.push(Replica {
                        name: peer.name,
                        shard,
                        address: peer.address,
                        key: peer.key,
                    });
                }
                _ => {
                    return Err(format!(
                        "{place}: expected 'network ID', 'quorum Q', 'checkpoint TICKS', 'retries N', 'log TICKS', 'from TICK', \
                         'replica NAME SHARD ADDRESS KEY' or 'shard K quorum Q', got '{line}'"
                    )
                    .into());
                }
            }
        }
        let network = network.ok_or("the manifest names no network ('network ID')")?;
        if replicas.is_empty() {
            return Err("the manifest lists no replica".into());
        }
        replicas.sort_by(|a, b| (a.shard, &a.name).cmp(&(b.shard, &b.name)));
        let shards = replicas
            .iter()
            .map(|replica| replica.shard)
            .max()
            .unwrap_or(0)
            + 1;
        let mut quorums: Vec<u32> = Vec::with_capacity(shards as usize);
        for shard in 0..shards {
            let size = replicas.iter().filter(|r| r.shard == shard).count() as u32;
            if size == 0 {
                return Err(format!(
                    "the manifest has replicas of shard {} but none of shard {shard}",
                    shards - 1
                )
                .into());
            }
            let wanted = own_quorums.remove(&shard).or(quorum).unwrap_or(1);
            if wanted > size {
                return Err(format!(
                    "shard {shard} has {size} replica(s): a quorum of {wanted} can never be met"
                )
                .into());
            }
            quorums.push(wanted);
        }
        if let Some((shard, _)) = own_quorums.first_key_value() {
            return Err(format!("a quorum is set for shard {shard}, which has no replica").into());
        }
        Ok(Manifest {
            network,
            checkpoint: checkpoint.unwrap_or(0),
            retries: retries.unwrap_or(0),
            log: log.unwrap_or(DEFAULT_LOG),
            from: from.unwrap_or(0),
            replicas,
            quorums,
        })
    }

    /// Number of shards of the network.
    #[must_use]
    pub fn shards(&self) -> u32 {
        self.quorums.len() as u32
    }

    /// Equal votes that commit a tick of `shard`.
    #[must_use]
    pub fn quorum(&self, shard: u32) -> usize {
        self.quorums[shard as usize] as usize
    }

    /// How the ticks of `shard` are committed.
    #[must_use]
    pub fn rule(&self, shard: u32) -> Rule {
        Rule {
            quorum: self.quorum(shard),
            size: self.group(shard).count(),
            retries: self.retries,
        }
    }

    /// The replicas of `shard`.
    pub fn group(&self, shard: u32) -> impl Iterator<Item = &Replica> {
        self.replicas.iter().filter(move |r| r.shard == shard)
    }

    /// The replica that proves `key`, if the manifest lists it.
    #[must_use]
    pub fn replica_with(&self, key: &PublicKey) -> Option<&Replica> {
        self.replicas.iter().find(|replica| replica.key == *key)
    }

    /// The replica named `name`.
    #[must_use]
    pub fn replica_named(&self, name: &str) -> Option<&Replica> {
        self.replicas.iter().find(|replica| replica.name == name)
    }

    /// Every replica but the one named `own`, as peers of the link.
    #[must_use]
    pub fn peers_of(&self, own: &str) -> Vec<Peer> {
        self.replicas
            .iter()
            .filter(|replica| replica.name != own)
            .map(|replica| Peer {
                name: replica.name.clone(),
                address: replica.address.clone(),
                key: replica.key,
            })
            .collect()
    }

    /// A hash of everything the manifest says, whatever its comments, spacing and line order.
    #[must_use]
    pub fn hash(&self) -> Hash {
        let mut text = format!(
            "spikke manifest 2\n{:016x}\n{}\n{}\n{}\n{}\n",
            self.network, self.checkpoint, self.retries, self.log, self.from
        );
        for (shard, quorum) in self.quorums.iter().enumerate() {
            let _ = writeln!(text, "shard {shard} quorum {quorum}");
        }
        for replica in &self.replicas {
            let _ = writeln!(
                text,
                "replica {} {} {} {}",
                replica.name, replica.shard, replica.address, replica.key
            );
        }
        digest::sha256(&[text.as_bytes()])
    }
}

fn positive(count: &str, place: &str) -> gpu::Result<u32> {
    match count.parse::<u32>() {
        Ok(count) if count > 0 => Ok(count),
        _ => Err(format!("{place}: a quorum is a number from 1, got '{count}'").into()),
    }
}

/// `error` without the "line 1: " a one-line peers file puts before it.
fn strip_line(error: &str) -> &str {
    error.strip_prefix("line 1: ").unwrap_or(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(byte: u8) -> String {
        format!("ed25519:{}", format!("{byte:02x}").repeat(32))
    }

    fn text() -> String {
        format!(
            "# two shards\nnetwork abc\nquorum 2\ncheckpoint 100\nretries 2\n\
             replica 1a 1 127.0.0.1:7003 {}\n\
             replica 0b 0 127.0.0.1:7002 {} # second\n\
             replica 0a 0 127.0.0.1:7001 {}\n\
             replica 0c 0 127.0.0.1:7004 {}\n\
             shard 1 quorum 1\n",
            key(3),
            key(2),
            key(1),
            key(4)
        )
    }

    #[test]
    fn parses_replicas_quorums_and_checkpoints() {
        let manifest = Manifest::parse(&text()).expect("manifest");
        assert_eq!(manifest.network, 0xabc);
        assert_eq!(manifest.checkpoint, 100);
        let rule = manifest.rule(0);
        assert_eq!((rule.quorum, rule.size, rule.retries), (2, 3, 2));
        assert!(Manifest::parse(&text().replace("retries 2", "retries 9")).is_err());
        assert_eq!(manifest.log, 4);
        let longer = Manifest::parse(&format!("{}log 50\n", text())).expect("manifest");
        assert_eq!(longer.log, 50);
        assert_ne!(longer.hash(), manifest.hash());
        assert!(Manifest::parse(&format!("{}log 0\n", text())).is_err());
        assert_eq!(manifest.from, 0);
        let later = Manifest::parse(&format!("{}from 70\n", text())).expect("manifest");
        assert_eq!(later.from, 70);
        assert_ne!(later.hash(), manifest.hash());
        assert!(Manifest::parse(&format!("{}from 0\n", text())).is_err());
        assert_eq!(manifest.shards(), 2);
        assert_eq!((manifest.quorum(0), manifest.quorum(1)), (2, 1));
        let names: Vec<&str> = manifest.replicas.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["0a", "0b", "0c", "1a"]);
        assert_eq!(manifest.group(0).count(), 3);
        let own = manifest.replica_with(&key(2).parse().unwrap()).expect("0b");
        assert_eq!((own.name.as_str(), own.shard), ("0b", 0));
        assert!(manifest.replica_with(&key(9).parse().unwrap()).is_none());
        assert_eq!(manifest.peers_of("0b").len(), 3);
        assert_eq!(manifest.replica_named("1a").map(|r| r.shard), Some(1));
    }

    #[test]
    fn the_hash_follows_the_content_not_the_writing() {
        let manifest = Manifest::parse(&text()).expect("manifest");
        let mut lines: Vec<&str> = text().leak().lines().collect();
        lines.reverse();
        let reordered = Manifest::parse(&lines.join("\n\n")).expect("manifest");
        assert_eq!(manifest.hash(), reordered.hash());
        let other = Manifest::parse(&text().replace("quorum 2", "quorum 3")).expect("manifest");
        assert_ne!(manifest.hash(), other.hash());
        let other = Manifest::parse(&text().replace("7003", "7005")).expect("manifest");
        assert_ne!(manifest.hash(), other.hash());
    }

    #[test]
    fn defaults_are_first_wins_and_no_checkpoints() {
        let manifest =
            Manifest::parse(&format!("network 1\nreplica a 0 h:1 {}", key(1))).expect("manifest");
        assert_eq!((manifest.quorum(0), manifest.checkpoint), (1, 0));
    }

    #[test]
    fn refuses_manifests_that_cannot_run() {
        let error = |text: String| Manifest::parse(&text).unwrap_err().to_string();
        assert!(error(format!("replica a 0 h:1 {}", key(1))).contains("names no network"));
        assert!(error("network 1".to_string()).contains("lists no replica"));
        assert!(error("network 1\nnetwork 2".to_string()).contains("given twice"));
        assert!(error("network xyz".to_string()).contains("hex digits"));
        assert!(error("network 1\nquorum 0".to_string()).contains("from 1"));
        assert!(error("network 1\nfoo".to_string()).contains("line 2: expected"));
        let one = format!("network 1\nreplica a 0 h:1 {}\n", key(1));
        assert!(error(format!("{one}quorum 2")).contains("can never be met"));
        assert!(error(format!("{one}replica b 2 h:2 {}", key(2))).contains("none of shard 1"));
        assert!(error(format!("{one}replica a 0 h:2 {}", key(2))).contains("has the name"));
        assert!(error(format!("{one}replica b 0 h:1 {}", key(2))).contains("has the address"));
        assert!(error(format!("{one}replica b 0 h:2 {}", key(1))).contains("has the key"));
        assert!(error(format!("{one}replica b 0 host {}", key(2))).contains("HOST:PORT"));
        assert!(error(format!("{one}shard 3 quorum 1")).contains("has no replica"));
    }
}
