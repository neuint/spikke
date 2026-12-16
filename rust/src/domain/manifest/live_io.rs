//! What a network file says of the signals a run takes from outside and the outputs it gives
//! while it runs: the `inputs` and `outputs` neurons and the `socket` they go through.

use std::net::SocketAddr;
use std::ops::Range;

use crate::domain::manifest::reading;
use crate::domain::manifest::yaml::{Entry, Node, Value};
use crate::domain::node_set::NodeSet;
use crate::platform::error;

/// Where the socket listens when the file says `inputs` or `outputs` and not `socket`.
pub const DEFAULT_SOCKET: &str = "127.0.0.1:9100";

/// The neurons a run takes signals into and sends the outputs of, and its socket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveIo {
    /// The neurons a client may send signals to: indices in the whole network.
    pub inputs: NodeSet,
    /// The neurons whose outputs go to the clients after every tick, in this order.
    pub outputs: NodeSet,
    /// Where the socket listens: an address of this machine only (loopback).
    pub socket: SocketAddr,
}

/// What `entries` say of the run's socket, for a network of `nodes` nodes: `None` when they
/// say nothing of it. `replicas` says whether the file lists replicas, whose run has no socket.
pub(super) fn read(entries: &[Entry], nodes: u64, replicas: bool) -> error::Result<Option<LiveIo>> {
    let inputs = reading::find(entries, "inputs");
    let outputs = reading::find(entries, "outputs");
    let socket = reading::find(entries, "socket");
    let Some(first) = inputs.or(outputs).or(socket) else {
        return Ok(None);
    };
    if replicas {
        return Err(format!(
            "line {}: {} only applies to a run of one process, and this file lists replicas: \
             leave out inputs, outputs and socket, or the replicas",
            first.line, first.key
        )
        .into());
    }
    if inputs.is_none() && outputs.is_none() {
        return Err(format!(
            "line {}: socket without inputs or outputs has nothing to send or take",
            first.line
        )
        .into());
    }
    let set = |entry: Option<&Entry>| match entry {
        Some(entry) => node_set(entry, nodes),
        None => Ok(NodeSet::default()),
    };
    Ok(Some(LiveIo {
        inputs: set(inputs)?,
        outputs: set(outputs)?,
        socket: match socket {
            Some(entry) => address(entry)?,
            None => DEFAULT_SOCKET
                .parse()
                .expect("the default socket is an address"),
        },
    }))
}

/// The neurons of `entry`: `FIRST..END`, one index, or a list of those, all below `nodes`.
fn node_set(entry: &Entry, nodes: u64) -> error::Result<NodeSet> {
    let items: Vec<&Node> = match &entry.value.value {
        Value::List(items) => items.iter().collect(),
        Value::Text(_) => vec![&entry.value],
        Value::Map(_) => return Err(takes(entry, entry.line).into()),
    };
    let mut ranges: Vec<Range<u64>> = Vec::with_capacity(items.len());
    for item in items {
        let Value::Text(written) = &item.value else {
            return Err(takes(entry, item.line).into());
        };
        let range = run(written).ok_or_else(|| takes(entry, item.line))?;
        if range.end > nodes {
            return Err(format!(
                "line {}: {} names neuron {}, and the network has {nodes}",
                item.line,
                entry.key,
                range.end - 1
            )
            .into());
        }
        ranges.push(range);
    }
    NodeSet::try_new(ranges).map_err(|e| format!("line {}: {}: {e}", entry.line, entry.key).into())
}

/// The refusal of a value of `entry` on `line`.
fn takes(entry: &Entry, line: usize) -> String {
    format!(
        "line {line}: {} takes neurons as FIRST..END, an index, or a list of those, like \
         [0..64, 100]",
        entry.key
    )
}

/// `FIRST..END` or one index.
fn run(written: &str) -> Option<Range<u64>> {
    match written.split_once("..") {
        Some((first, end)) => Some(first.trim().parse().ok()?..end.trim().parse().ok()?),
        None => {
            let node: u64 = written.trim().parse().ok()?;
            Some(node..node.checked_add(1)?)
        }
    }
}

/// The socket's address: an IP address of this machine and a port.
fn address(entry: &Entry) -> error::Result<SocketAddr> {
    let written = reading::text(entry)?;
    match written.parse::<SocketAddr>() {
        Ok(address) if address.ip().is_loopback() => Ok(address),
        _ => Err(format!(
            "line {}: socket takes an address of this machine and a port, like {DEFAULT_SOCKET} \
             (it lets a client change the run, so nothing from another machine reaches it), \
             got '{written}'",
            entry.line
        )
        .into()),
    }
}

#[cfg(test)]
mod tests;
