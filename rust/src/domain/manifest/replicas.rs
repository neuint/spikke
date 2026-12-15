//! The replicas a network file lists, each with what it says of its own machine, and the
//! quorum of every shard.

use crate::domain::manifest::members::Replica;
use crate::domain::manifest::own::Own;
use crate::domain::manifest::reading;
use crate::domain::manifest::yaml::{Entry, Value};
use crate::platform::error;

/// The replicas of a file, in the order of shard and then name.
#[derive(Default)]
pub(super) struct Listed {
    pub(super) replicas: Vec<Replica>,
    /// What each says of its own machine, in the order of `replicas`.
    pub(super) owns: Vec<Own>,
}

/// The replicas the file lists, each of a shard below `shards`: none in a file that only
/// describes a network to create.
pub(super) fn listed(entries: &[Entry], shards: u32) -> error::Result<Listed> {
    let Some(entry) = reading::find(entries, "replicas") else {
        return Ok(Listed::default());
    };
    let items = match &entry.value.value {
        Value::List(items) => items,
        Value::Text(text) if text.is_empty() => return Ok(Listed::default()),
        Value::Text(_) | Value::Map(_) => {
            return Err(format!(
                "line {}: replicas takes a list with an entry for each replica",
                entry.line
            )
            .into());
        }
    };
    let mut read: Vec<(Replica, Own)> = Vec::with_capacity(items.len());
    for item in items {
        let (replica, own) = reading::replica(item)?;
        if replica.shard >= shards {
            return Err(format!(
                "line {}: replica '{}' is of shard {} and the network has {shards} shard(s), \
                 numbered from 0",
                item.line, replica.name, replica.shard
            )
            .into());
        }
        for (other, _) in &read {
            let same = if other.name == replica.name {
                "name"
            } else if other.address == replica.address {
                "address"
            } else if other.key == replica.key {
                "key"
            } else {
                continue;
            };
            return Err(format!(
                "line {}: replica '{}' has the {same} of '{}'",
                item.line, replica.name, other.name
            )
            .into());
        }
        read.push((replica, own));
    }
    read.sort_by(|(a, _), (b, _)| (a.shard, &a.name).cmp(&(b.shard, &b.name)));
    let (replicas, owns) = read.into_iter().unzip();
    Ok(Listed { replicas, owns })
}

/// The quorum of every shard: its own if its entry of `shards` set one, else the file's
/// `quorum`, else 1. When the file lists replicas, every shard has one and no quorum asks for
/// more than its shard has.
pub(super) fn quorums(
    entries: &[Entry],
    own_quorums: &[Option<u32>],
    replicas: &[Replica],
) -> error::Result<Vec<u32>> {
    let every: Option<u32> = reading::find(entries, "quorum")
        .map(reading::quorum)
        .transpose()?;
    let mut quorums: Vec<u32> = Vec::with_capacity(own_quorums.len());
    for (shard, own) in own_quorums.iter().enumerate() {
        let wanted = own.or(every).unwrap_or(1);
        let size = replicas
            .iter()
            .filter(|replica| replica.shard as usize == shard)
            .count();
        if !replicas.is_empty() && size == 0 {
            return Err(format!(
                "the network file lists replicas but none of shard {shard}: every shard of a run \
                 has one"
            )
            .into());
        }
        if !replicas.is_empty() && wanted as usize > size {
            return Err(format!(
                "shard {shard} has {size} replica(s): a quorum of {wanted} can never be met"
            )
            .into());
        }
        quorums.push(wanted);
    }
    Ok(quorums)
}
