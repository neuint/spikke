//! This machine's own files: the list, with what a run that holds one says of it, and whole
//! records of a section.

use std::io;
use std::time::Duration;

use serde_json::{Value, json};

use crate::commands::monitor::http::{self, BYTES, JSON, Response};
use crate::commands::monitor::service::{Monitor, MonitoredFile};
use crate::commands::monitor::waiting::MAX_WAIT_SECONDS;
use crate::domain::format::Shape;
use crate::domain::traffic::{self, Traffic};
use crate::engine::graph_file::{GraphFile, Section};
use crate::engine::live::{self, Reply};

impl Monitor {
    /// Answers a request about one of this machine's own files.
    pub(super) fn local(&self, name: &str, rest: &[&str], query: &str) -> Response {
        let Some(file) = self.files.iter().find(|file| file.name == name) else {
            return Response::error(404, &format!("no file named '{name}' is monitored"));
        };
        match rest {
            // The longer view: a minute a point, a day at most.
            ["traffic"] if http::query_value(query, "history").is_some() => {
                if http::query_value(query, "history").as_deref() != Some("minutes") {
                    return Response::error(400, "history must be minutes");
                }
                match live::ask(&file.path, "traffic history") {
                    Some(reply) => from_replica(reply),
                    // Nobody runs the file: what its last run kept, as far as it is still
                    // within the last day.
                    None => {
                        let mut traffic = Traffic::default();
                        if let Some(kept) = kept_of(file) {
                            traffic.restore_history(&kept["traffic"]);
                        }
                        Response::json(200, &traffic.history(traffic::now_ms()))
                    }
                }
            }
            ["traffic"] => match live::ask(&file.path, "traffic") {
                Some(reply) => from_replica(reply),
                None => Response::json(200, &json!({ "samples": [], "peers": [] })),
            },
            // What happened in the run that holds the file, from event number `after` on.
            ["events"] => {
                let after = http::query_value(query, "after").unwrap_or_else(|| "0".to_string());
                let Ok(after) = after.parse::<u64>() else {
                    return Response::error(400, "after must be a whole number");
                };
                let wait = match http::query_value(query, "wait") {
                    None => 0,
                    Some(wait) => match wait.parse::<u64>() {
                        Ok(wait) => wait.min(MAX_WAIT_SECONDS),
                        Err(_) => return Response::error(400, "wait must be whole seconds"),
                    },
                };
                self.events(file, after, Duration::from_secs(wait))
            }
            ["bytes"] => bytes(file, query),
            _ => Response::error(404, "no such request"),
        }
    }

    /// Every monitored file in the shape the web application lists replicas in. A file that
    /// can't be read (missing, not a graph file, interrupted, held by a run) is listed with the
    /// reason in `error`.
    pub(super) fn list(&self) -> Vec<Value> {
        self.files
            .iter()
            .map(|file| {
                if let Some(running) = running_entry(self.name(), file) {
                    return running;
                }
                match GraphFile::open_read_only(&file.path) {
                    Ok(graph) => {
                        let shape = Some(graph.shape());
                        entry(self.name(), file, shape, graph.tick(), None)
                    }
                    Err(err) => entry(self.name(), file, None, 0, Some(err.to_string())),
                }
            })
            .collect()
    }
}

/// What the last run of `file` kept for the monitor (`live::keep`), when it was a run of the
/// network the file holds now.
pub(super) fn kept_of(file: &MonitoredFile) -> Option<Value> {
    let shape = GraphFile::open_read_only(&file.path).ok()?.shape();
    let network = shape.network;
    live::kept(&file.path, &shape)
        .filter(|kept| kept["network"].as_str() == Some(&format!("{network:016x}")))
}

/// A replica's answer as the monitor's own.
pub(super) fn from_replica(reply: io::Result<Reply>) -> Response {
    match reply {
        Ok(reply) => {
            let content_type = match reply.kind {
                live::Kind::Json => JSON,
                live::Kind::Bytes => BYTES,
            };
            Response::new(reply.status, content_type, reply.body)
        }
        Err(err) => Response::error(
            503,
            &format!("the replica that holds the file gave no answer: {err}"),
        ),
    }
}

/// The entry of a file that a replica on this machine holds, from what the replica says about
/// itself; `None` when no replica answers for the file.
fn running_entry(machine: &str, file: &MonitoredFile) -> Option<Value> {
    let reply = live::ask(&file.path, "status")?.ok()?;
    let mut status: Value = serde_json::from_slice(&reply.body).ok()?;
    let fields = status.as_object_mut()?;
    if reply.status != 200 || !fields.contains_key("sizes") {
        return None;
    }
    fields.insert("name".to_string(), json!(file.name));
    fields.insert("machine".to_string(), json!(machine));
    fields.insert("file".to_string(), json!(file.path.display().to_string()));
    fields.insert("running".to_string(), json!(true));
    fields.insert("error".to_string(), Value::Null);
    Some(status)
}

/// One file in the shape the web application lists replicas in. `sizes` is the whole space of
/// the network; the file holds `nodeCount` nodes of it from node `firstNode` on, as shard
/// `shard` of `shardCount`. Files with the same `network` are parts of one network. `tick` is
/// how many ticks the file has been through.
fn entry(
    machine: &str,
    file: &MonitoredFile,
    shape: Option<Shape>,
    tick: u64,
    error: Option<String>,
) -> Value {
    let sizes: &[u32] = shape
        .as_ref()
        .map_or(&[], |shape| shape.dimensions.used_sizes());
    json!({
        "name": file.name,
        "machine": machine,
        "network": shape.map_or(String::new(), |shape| format!("{:016x}", shape.network)),
        "shard": shape.map_or(0, |shape| shape.shard.index()),
        "shardCount": shape.map_or(0, |shape| shape.shard.count()),
        "firstNode": shape.map_or(0, |shape| shape.first_node),
        "nodeCount": shape.map_or(0, |shape| shape.nodes),
        "file": file.path.display().to_string(),
        "tier": "",
        "adapter": "",
        "tick": tick,
        "state": "not_running",
        "running": false,
        "sizes": sizes,
        "edgesPerNode": shape.map_or(0, |shape| shape.edges_per_node),
        "channels": shape.map_or(0, |shape| shape.channels),
        "error": error,
    })
}

/// The answer to `bytes?section=…&first=…&count=…`: `count` whole records of `section` from
/// record `first` on, as raw bytes. Records past the end of the section are left out.
fn bytes(file: &MonitoredFile, query: &str) -> Response {
    let mut section: Option<&str> = None;
    let mut first: Option<&str> = None;
    let mut count: Option<&str> = None;
    for pair in query.split('&') {
        match pair.split_once('=') {
            Some(("section", value)) => section = Some(value),
            Some(("first", value)) => first = Some(value),
            Some(("count", value)) => count = Some(value),
            _ => {}
        }
    }
    // The outputs of a tick are in no file: only a process that runs it has them.
    let (name, section) = match section {
        Some("neurons") => ("nodes", Some(Section::Nodes)),
        Some("synapses") => ("edges", Some(Section::Edges)),
        Some("inboxes") => ("inboxes", Some(Section::Inboxes)),
        Some("outputs") => ("outputs", None),
        _ => return Response::error(400, "section must be neurons, synapses, inboxes or outputs"),
    };
    let number = |text: Option<&str>| text.and_then(|text| text.parse::<u64>().ok());
    let (Some(first), Some(count)) = (number(first), number(count)) else {
        return Response::error(400, "first and count must be whole numbers");
    };

    // A replica that holds the file has its records, and the file's lock.
    if let Some(reply) = live::ask(&file.path, &format!("bytes {name} {first} {count}")) {
        return from_replica(reply);
    }
    let Some(section) = section else {
        return Response::error(
            404,
            "a graph file has no outputs: they exist only while a replica runs",
        );
    };
    let graph = match GraphFile::open_read_only(&file.path) {
        Ok(graph) => graph,
        Err(err) => return Response::error(409, &err.to_string()),
    };
    let range = match live::byte_range(graph.shape(), section, first, count) {
        Ok(range) => range,
        Err(reason) => return Response::error(400, &reason),
    };
    let len = usize::try_from(range.end - range.start).expect("at most MAX_BYTES_PER_REQUEST");
    let mut body = vec![0u8; len];
    if len > 0
        && let Err(err) = graph.read_at(section, range.start, &mut body)
    {
        return Response::error(500, &err.to_string());
    }
    Response::new(200, BYTES, body)
}

#[cfg(test)]
mod tests;
