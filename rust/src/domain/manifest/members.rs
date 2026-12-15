//! A manifest once read: the network and its shards, the replicas of each shard, the quorums,
//! and the hash every replica of a run must agree on.

use std::fmt::Write as _;
use std::ops::Range;

use crate::domain::format::{Dimensions, Shape, Shard};
use crate::domain::vote::Rule;
use crate::platform::error;
use crate::platform::hash::{self, Hash};
use crate::platform::identity::PublicKey;
use crate::platform::link::Peer;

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

/// What a network file says of the network and its run: what every replica must agree on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// The id of the network the run computes: the file's, or the one that follows from it.
    pub network: u64,
    /// The space the network's nodes live in.
    pub dimensions: Dimensions,
    /// Edges of every node.
    pub edges_per_node: u64,
    /// The nodes of each shard, in shard order: they cover the space.
    pub(super) ranges: Vec<Range<u64>>,
    /// Ticks between two writes of the files; 0 writes them only when the run ends.
    pub checkpoint: u64,
    /// Times a tick whose votes can't give a quorum is computed again by every replica of its
    /// shard; 0 = never, the run stops.
    pub retries: u32,
    /// Ticks whose votes and signals between shards every replica keeps after it completed
    /// them: what a replica that is behind computes the ticks it missed from.
    pub log: u64,
    /// The tick count this manifest holds from, when it takes over a run that another manifest
    /// started (see `commands/replica`); 0 for the manifest a run starts with.
    pub from: u64,
    /// Every replica, in the order of shard and then name. None in a file that only describes
    /// a network to create.
    pub replicas: Vec<Replica>,
    /// The quorum of each shard: `quorums[k]` equal votes commit a tick of shard `k`.
    pub(super) quorums: Vec<u32>,
}

impl Manifest {
    /// Number of shards of the network.
    #[must_use]
    pub fn shards(&self) -> u32 {
        self.quorums.len() as u32
    }

    /// The nodes of every shard, in shard order.
    #[must_use]
    pub fn ranges(&self) -> &[Range<u64>] {
        &self.ranges
    }

    /// The shape of the file of `shard`, before its model and set-up files are known.
    pub fn shape(&self, shard: u32) -> error::Result<Shape> {
        let part = Shard::try_new(shard, self.shards())?;
        let range = self.ranges[shard as usize].clone();
        Shape::try_new_part(
            self.dimensions,
            self.edges_per_node,
            part,
            range,
            self.network,
        )
    }

    /// Whether `other` describes the same network, split the same way: its id, its space, its
    /// edges and the nodes of every shard. What a run keeps when its replicas change.
    #[must_use]
    pub fn same_network(&self, other: &Manifest) -> bool {
        self.network == other.network
            && self.dimensions == other.dimensions
            && self.edges_per_node == other.edges_per_node
            && self.ranges == other.ranges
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

    /// The replica a machine says it is: the one that proves `key`, else the one named `name`,
    /// else the only replica of `shard`. `None` when nothing is given, and when only a shard is
    /// and it has no replica or several. An error when what is given names no replica, `shard`
    /// is not a shard of the network, or two of them disagree.
    pub fn find_replica(
        &self,
        key: Option<&PublicKey>,
        name: Option<&str>,
        shard: Option<u32>,
    ) -> error::Result<Option<&Replica>> {
        if let Some(shard) = shard.filter(|shard| *shard >= self.shards()) {
            return Err(format!(
                "shard {shard} is not a shard of the network: it has {} shard(s), numbered from 0",
                self.shards()
            )
            .into());
        }
        let by_key = match key {
            Some(key) => Some(
                self.replica_with(key)
                    .ok_or_else(|| format!("no replica has the key {key}"))?,
            ),
            None => None,
        };
        let by_name = match name {
            Some(name) => Some(self.replica_named(name).ok_or_else(|| {
                let names: Vec<&str> = self.replicas.iter().map(|r| r.name.as_str()).collect();
                format!(
                    "no replica is named '{name}' (the replicas: {})",
                    names.join(", ")
                )
            })?),
            None => None,
        };
        let found = match (by_key, by_name) {
            (Some(proved), Some(named)) if proved.name != named.name => {
                return Err(format!(
                    "the key is that of replica '{}', not of '{}'",
                    proved.name, named.name
                )
                .into());
            }
            (Some(replica), _) | (None, Some(replica)) => Some(replica),
            (None, None) => None,
        };
        match (found, shard) {
            (Some(replica), Some(shard)) if replica.shard != shard => Err(format!(
                "replica '{}' is of shard {}, not of shard {shard}",
                replica.name, replica.shard
            )
            .into()),
            (Some(replica), _) => Ok(Some(replica)),
            (None, Some(shard)) => {
                let mut group = self.group(shard);
                Ok(group.next().filter(|_| group.next().is_none()))
            }
            (None, None) => Ok(None),
        }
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

    /// A hash of everything replicas must agree on, whatever the file's comments, order and
    /// quotes: the network and its shards, the settings of the run, and every replica's name,
    /// shard, address and key.
    #[must_use]
    pub fn hash(&self) -> Hash {
        let sizes: Vec<String> = self
            .dimensions
            .used_sizes()
            .iter()
            .map(u32::to_string)
            .collect();
        let mut text = format!(
            "spikke manifest 3\n{:016x}\n{}\n{}\n{}\n{}\n{}\n{}\n",
            self.network,
            sizes.join("x"),
            self.edges_per_node,
            self.checkpoint,
            self.retries,
            self.log,
            self.from
        );
        for (shard, (range, quorum)) in self.ranges.iter().zip(&self.quorums).enumerate() {
            let neurons = range.end - range.start;
            let _ = writeln!(text, "shard {shard} neurons {neurons} quorum {quorum}");
        }
        for replica in &self.replicas {
            let _ = writeln!(
                text,
                "replica {} {} {} {}",
                replica.name, replica.shard, replica.address, replica.key
            );
        }
        hash::sha256(&[text.as_bytes()])
    }
}

#[cfg(test)]
mod tests;
