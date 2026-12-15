//! Reading the values of a network file: what each kind of key takes, from the text written,
//! with the line in every refusal.

use std::str::FromStr;

use crate::domain::manifest::members::Replica;
use crate::domain::manifest::own::Own;
use crate::domain::manifest::yaml::{Entry, Node, Value};
use crate::platform::error;
use crate::platform::identity::PublicKey;
use crate::platform::link;

/// The most shards `shards: COUNT` can ask for. A list has an entry for each shard, so the
/// file's own length bounds it; a count is one number, and this keeps it from asking for more
/// shards than any run has machines (and the reader from making a table of billions).
pub(super) const MAX_COUNTED_SHARDS: u32 = 1 << 16;

/// The keys a replica of `replicas` takes: who it is, then what its machine runs with.
const REPLICA_KEYS: [&str; 10] = [
    "name",
    "shard",
    "address",
    "key",
    "file",
    "identity",
    "listen",
    "adapter",
    "ram-budget",
    "gpu-budget",
];

/// What an entry of `shards` says of its shard; nothing for a shard that leaves both out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ShardEntry {
    /// The nodes it holds, when the file says.
    pub(super) neurons: Option<u64>,
    /// Its own quorum, when the file gives it one.
    pub(super) quorum: Option<u32>,
}

/// The entries of `node`, which must be a map with no key outside `known`. `what` names it in
/// a refusal: "a network file", "a shard", "a replica".
pub(super) fn entries<'a>(
    node: &'a Node,
    what: &str,
    known: &[&str],
) -> error::Result<&'a [Entry]> {
    let Value::Map(entries) = &node.value else {
        return Err(format!(
            "line {}: {what} is keys and their values, like '{}: …'",
            node.line, known[0]
        )
        .into());
    };
    for entry in entries {
        if !known.contains(&entry.key.as_str()) {
            return Err(format!(
                "line {}: '{}' is not a key of {what} (its keys: {})",
                entry.line,
                entry.key,
                known.join(", ")
            )
            .into());
        }
    }
    Ok(entries)
}

/// The entry of `key`, if the file has it.
pub(super) fn find<'a>(entries: &'a [Entry], key: &str) -> Option<&'a Entry> {
    entries.iter().find(|entry| entry.key == key)
}

/// The one value of `entry`, as written.
pub(super) fn text(entry: &Entry) -> error::Result<&str> {
    match &entry.value.value {
        Value::Text(text) => Ok(text),
        Value::List(_) | Value::Map(_) => Err(format!(
            "line {}: '{}' takes one value, not a list or a map",
            entry.line, entry.key
        )
        .into()),
    }
}

/// The one value of `entry`, which must say something.
pub(super) fn filled(entry: &Entry) -> error::Result<&str> {
    match text(entry)? {
        "" => Err(format!("line {}: {} has no value", entry.line, entry.key).into()),
        written => Ok(written),
    }
}

/// The files of `entry`: one, or a list of them.
pub(super) fn files(entry: &Entry) -> error::Result<Vec<String>> {
    let Value::List(items) = &entry.value.value else {
        return match &entry.value.value {
            Value::Map(_) => Err(format!(
                "line {}: {} takes a file or a list of files",
                entry.line, entry.key
            )
            .into()),
            _ => Ok(vec![filled(entry)?.to_string()]),
        };
    };
    let mut files = Vec::with_capacity(items.len());
    for item in items {
        match &item.value {
            Value::Text(file) if !file.is_empty() => files.push(file.clone()),
            _ => {
                return Err(
                    format!("line {}: an entry of {} is one file", item.line, entry.key).into(),
                );
            }
        }
    }
    Ok(files)
}

/// The value of `entry` as a number that `allowed` holds for; `takes` says what the key takes.
pub(super) fn number<T: FromStr + Copy>(
    entry: &Entry,
    takes: &str,
    allowed: impl Fn(T) -> bool,
) -> error::Result<T> {
    let written = text(entry)?;
    let number: Option<T> = written.parse().ok().filter(|number| allowed(*number));
    number.ok_or_else(|| {
        format!(
            "line {}: {} takes {takes}, got '{written}'",
            entry.line, entry.key
        )
        .into()
    })
}

/// A network id: up to 16 hex digits, whatever YAML would make of them (`1e5`, `0010`).
pub(super) fn network_id(entry: &Entry) -> error::Result<u64> {
    let written = text(entry)?;
    let hex = !written.is_empty()
        && written.len() <= 16
        && written.bytes().all(|byte| byte.is_ascii_hexdigit());
    if !hex {
        return Err(format!(
            "line {}: network takes an id of up to 16 hex digits, got '{written}'",
            entry.line
        )
        .into());
    }
    Ok(u64::from_str_radix(written, 16).expect("up to 16 hex digits fit in a u64"))
}

/// A quorum: equal votes that commit a tick.
pub(super) fn quorum(entry: &Entry) -> error::Result<u32> {
    number(entry, "a number of replicas from 1", |quorum: u32| {
        quorum > 0
    })
}

/// What `entry`, the `shards` key, says of every shard, in shard order: a count of shards that
/// say nothing of themselves, or a list with an entry for each.
pub(super) fn shards(entry: &Entry) -> error::Result<Vec<ShardEntry>> {
    let takes = format!(
        "a count of shards from 1 to {MAX_COUNTED_SHARDS}, or a list with an entry for each shard"
    );
    match &entry.value.value {
        Value::Text(_) => {
            let allowed = |count: u32| (1..=MAX_COUNTED_SHARDS).contains(&count);
            let count: u32 = number(entry, &takes, allowed)?;
            Ok(vec![ShardEntry::default(); count as usize])
        }
        Value::List(items) => items.iter().map(shard).collect(),
        Value::Map(_) => Err(format!("line {}: shards takes {takes}", entry.line).into()),
    }
}

/// One entry of a `shards` list: nothing (`-` or `{}`), or its `neurons`, its `quorum` or both.
fn shard(item: &Node) -> error::Result<ShardEntry> {
    if item.value == Value::Text(String::new()) {
        return Ok(ShardEntry::default());
    }
    let entries = entries(item, "a shard", &["neurons", "quorum"])?;
    let neurons = |entry| {
        number(entry, "a number of neurons from 1", |neurons: u64| {
            neurons > 0
        })
    };
    Ok(ShardEntry {
        neurons: find(entries, "neurons").map(neurons).transpose()?,
        quorum: find(entries, "quorum").map(quorum).transpose()?,
    })
}

/// One entry of the `replicas` list: its name, shard, address and key, all of them, and what
/// it says of its own machine.
pub(super) fn replica(item: &Node) -> error::Result<(Replica, Own)> {
    let entries = entries(item, "a replica", &REPLICA_KEYS)?;
    let required = |key: &str| {
        find(entries, key).ok_or_else(|| format!("line {}: a replica has no '{key}'", item.line))
    };
    let name = required("name")?;
    let address = required("address")?;
    let key = required("key")?;
    if !link::is_name(text(name)?) {
        return Err(format!(
            "line {}: a name is made of letters, digits, '.', '_' and '-', got '{}'",
            name.line,
            text(name)?
        )
        .into());
    }
    if !link::is_address(text(address)?) {
        return Err(format!(
            "line {}: an address is HOST:PORT, got '{}'",
            address.line,
            text(address)?
        )
        .into());
    }
    let proved: PublicKey = text(key)?
        .parse()
        .map_err(|e| format!("line {}: {e}", key.line))?;
    let replica = Replica {
        name: text(name)?.to_string(),
        shard: number(
            required("shard")?,
            "the number of a shard, from 0",
            |_: u32| true,
        )?,
        address: text(address)?.to_string(),
        key: proved,
    };
    Ok((replica, Own::read(entries)?))
}
