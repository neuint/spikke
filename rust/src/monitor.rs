//! What `spikke monitor` answers: the web application's files, and under `/api/` the graph files
//! it was started with. Pure request-to-response logic over the files; the sockets are in
//! `monitor_server.rs`.
//!
//! The monitor only reads. It opens a file for each request under a shared lock, so it never
//! keeps a run from taking the file, and reports a file that a run holds as busy.
//!
//! A monitor can be given peers: other monitors, reached over the encrypted link. It then lists
//! their files next to its own and passes on requests for their bytes, so the page shows every
//! part of a network that any reachable machine holds. No monitor is special: each answers its
//! peers only about its own files (under `/peer/`), so a question never travels further than one
//! machine and can't go in circles.
//!
//! A file that a run on this machine holds (a replica, or a run of one process) is shown live:
//! the run answers for it over its local socket (`live.rs`) with its state, its traffic and its
//! records as they were after its latest tick. Any other file is listed as "not running" with the tick its last run left it
//! at and no traffic. The inboxes are what the nodes were sent in that tick. The outputs of a
//! tick are in no file: a replica answers with those of its latest tick, and for a file nobody
//! runs that section is "not found".

use std::io;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::events::Events;
use crate::format::{INBOX_VALUE_BYTES, NODE_BYTES, Shape};
use crate::graph_file::{GraphFile, Section};
use crate::link::{Answer, Peer};
use crate::live::{self, Reply};
use crate::traffic::{self, Traffic};
use crate::web_assets;

/// The largest byte range one request may ask for (1 MiB), so a request can't make the monitor
/// allocate without bound.
pub const MAX_BYTES_PER_REQUEST: u64 = 1 << 20;

const JSON: &str = "application/json";
const BYTES: &str = "application/octet-stream";

/// The method of a request, as far as the monitor tells them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// `GET`.
    Get,
    /// `OPTIONS`: a browser's question before a cross-origin request.
    Options,
    /// Anything else; refused.
    Other,
}

/// The parts of an HTTP request the monitor looks at.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// The method.
    pub method: Method,
    /// Path and query, as sent: `/api/replicas/g.bin/bytes?section=neurons&first=0&count=8`.
    pub url: &'a str,
    /// The `Host` header.
    pub host: Option<&'a str>,
    /// The `Origin` header; browsers send it with requests made by scripts.
    pub origin: Option<&'a str>,
    /// The `Authorization` header.
    pub authorization: Option<&'a str>,
}

/// An answer, ready to be sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    /// HTTP status code.
    pub status: u16,
    /// `Content-Type` of the body.
    pub content_type: &'static str,
    /// The body.
    pub body: Vec<u8>,
    /// The other origin this answer may be read from (the development server), if any.
    pub allow_origin: Option<String>,
}

impl Response {
    fn new(status: u16, content_type: &'static str, body: Vec<u8>) -> Response {
        Response {
            status,
            content_type,
            body,
            allow_origin: None,
        }
    }

    fn json(status: u16, value: &Value) -> Response {
        Response::new(status, JSON, value.to_string().into_bytes())
    }

    fn error(status: u16, message: &str) -> Response {
        Response::json(status, &json!({ "error": message }))
    }
}

/// A graph file the monitor shows, under the name the web application asks for it by.
#[derive(Clone, Debug, PartialEq, Eq)]
struct MonitoredFile {
    name: String,
    path: PathBuf,
}

/// The other monitors a monitor can ask.
pub trait Peers: Sync {
    /// The peers, in a fixed order.
    fn list(&self) -> Vec<Peer>;

    /// Asks the peer named `name` for `url`; the error says why no answer came.
    fn ask(&self, name: &str, url: &str) -> Result<Answer, String>;
}

/// This machine among its peers.
struct Machine {
    /// What this machine's own files are listed under.
    name: String,
    /// Its public key, as text.
    key: String,
    peers: Box<dyn Peers>,
}

/// The state of one monitor: the files, the token, and who may ask.
pub struct Monitor {
    files: Vec<MonitoredFile>,
    token: String,
    port: u16,
    dev_origin: Option<String>,
    machine: Option<Machine>,
    /// How many requests are waiting for events right now.
    waiting: AtomicUsize,
    /// Raised when the monitor ends: nothing waits any longer.
    stopping: AtomicBool,
}

/// The longest a request for events may wait for one to happen, in seconds: well below the
/// link's own patience, so an answer passed on by a peer still arrives.
pub const MAX_WAIT_SECONDS: u64 = 5;
/// How many requests may wait for events at once; one more is answered at once.
pub const MAX_WAITING: usize = 16;
/// How often a waiting request looks for new events.
const WAIT_POLL: Duration = Duration::from_millis(200);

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

    fn name(&self) -> &str {
        self.machine
            .as_ref()
            .map_or(LOCAL_NAME, |machine| machine.name.as_str())
    }

    /// Answers a peer's question, which arrived over the encrypted link from a machine that
    /// proved a listed key: about this machine's own files only.
    #[must_use]
    pub fn respond_peer(&self, url: &str) -> Response {
        let (path, query) = url.split_once('?').unwrap_or((url, ""));
        let Some(peer_path) = path.strip_prefix("/peer/") else {
            return Response::error(404, "no such request");
        };
        let parts: Vec<String> = peer_path.split('/').map(percent_decode).collect();
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        match parts.as_slice() {
            ["hello"] => Response::json(200, &json!({ "ok": true })),
            ["replicas"] => Response::json(200, &Value::Array(self.list())),
            ["replicas", name, rest @ ..] => self.local(name, rest, query),
            _ => Response::error(404, "no such request"),
        }
    }

    /// Whether the answer to `url` may take a while: a request for events that says how long
    /// it waits for one. The HTTP loop answers such a request on a thread of its own.
    #[must_use]
    pub fn may_wait(&self, url: &str) -> bool {
        let (path, query) = url.split_once('?').unwrap_or((url, ""));
        path.ends_with("/events")
            && query_value(query, "wait").is_some()
            && self.waiting.load(Ordering::SeqCst) < MAX_WAITING
    }

    /// Ends every wait: the monitor is stopping.
    pub fn stop(&self) {
        self.stopping.store(true, Ordering::SeqCst);
    }

    /// The events of `file` from number `after` on: from the run that holds it, or what its
    /// last run kept. With `wait`, the answer comes when there is an event to tell, or after
    /// that long.
    fn events(&self, file: &MonitoredFile, after: u64, wait: Duration) -> Response {
        let ask = || match live::ask(&file.path, &format!("events {after}")) {
            Some(reply) => from_replica(reply),
            None => {
                let mut events = Events::default();
                if let Some(kept) = kept_of(file) {
                    events.restore(&kept["events"]);
                }
                Response::json(200, &events.page(after))
            }
        };
        let has_events = |response: &Response| {
            serde_json::from_slice::<Value>(&response.body).is_ok_and(|page| {
                page["events"]
                    .as_array()
                    .is_some_and(|list| !list.is_empty())
            })
        };
        if wait.is_zero() || self.waiting.fetch_add(1, Ordering::SeqCst) >= MAX_WAITING {
            if !wait.is_zero() {
                self.waiting.fetch_sub(1, Ordering::SeqCst);
            }
            return ask();
        }
        let started = Instant::now();
        let response = loop {
            let response = ask();
            let over = started.elapsed() >= wait || self.stopping.load(Ordering::SeqCst);
            if response.status != 200 || has_events(&response) || over {
                break response;
            }
            thread::sleep(WAIT_POLL);
        };
        self.waiting.fetch_sub(1, Ordering::SeqCst);
        response
    }

    /// The address to open in a browser, token included.
    #[must_use]
    pub fn link(&self) -> String {
        format!("http://127.0.0.1:{}/?token={}", self.port, self.token)
    }

    /// Answers one request.
    #[must_use]
    pub fn respond(&self, request: &Request<'_>) -> Response {
        // A page on another site can make a browser send requests to a local port, and can even
        // point its own domain at 127.0.0.1. The Host and Origin checks refuse both; the token
        // keeps out other programs on this machine.
        if !request.host.is_some_and(|host| self.is_own_host(host)) {
            return Response::error(403, "this monitor only answers on its loopback address");
        }
        let allow_origin = match request.origin {
            None => None,
            Some(origin) if self.is_own_origin(origin) => None,
            Some(origin) if self.dev_origin.as_deref() == Some(origin) => Some(origin.to_string()),
            Some(_) => return Response::error(403, "requests from other sites are refused"),
        };
        let mut response = match request.method {
            Method::Options if allow_origin.is_some() => Response::new(204, JSON, Vec::new()),
            Method::Get => self.get(request),
            Method::Options | Method::Other => {
                Response::error(405, "the monitor only reads: use GET")
            }
        };
        response.allow_origin = allow_origin;
        response
    }

    fn is_own_host(&self, host: &str) -> bool {
        host == format!("127.0.0.1:{}", self.port) || host == format!("localhost:{}", self.port)
    }

    fn is_own_origin(&self, origin: &str) -> bool {
        origin
            .strip_prefix("http://")
            .is_some_and(|host| self.is_own_host(host))
    }

    fn get(&self, request: &Request<'_>) -> Response {
        let (path, query) = request.url.split_once('?').unwrap_or((request.url, ""));
        let Some(api_path) = path.strip_prefix("/api/") else {
            // The page and its scripts carry no secrets and are loaded by the browser itself,
            // which can't add the token: they are served without it.
            return match web_assets::find(path) {
                Some(asset) => Response::new(200, asset.content_type, asset.bytes.to_vec()),
                None => Response::error(404, "no such file"),
            };
        };
        if !self.has_token(request.authorization) {
            return Response::error(
                401,
                "missing or wrong token: open the link the monitor printed",
            );
        }
        let parts: Vec<String> = api_path.split('/').map(percent_decode).collect();
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        match parts.as_slice() {
            ["machines"] => Response::json(200, &self.machines()),
            ["replicas"] => Response::json(200, &self.list_everywhere()),
            ["replicas", name, rest @ ..] => match query_value(query, "machine") {
                Some(machine) if machine != self.name() => {
                    self.forward(&machine, name, rest, query)
                }
                _ => self.local(name, rest, query),
            },
            _ => Response::error(404, "no such request"),
        }
    }

    /// Answers a request about one of this machine's own files.
    fn local(&self, name: &str, rest: &[&str], query: &str) -> Response {
        let Some(file) = self.files.iter().find(|file| file.name == name) else {
            return Response::error(404, &format!("no file named '{name}' is monitored"));
        };
        match rest {
            // The longer view: a minute a point, a day at most.
            ["traffic"] if query_value(query, "history").is_some() => {
                if query_value(query, "history").as_deref() != Some("minutes") {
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
                let after = query_value(query, "after").unwrap_or_else(|| "0".to_string());
                let Ok(after) = after.parse::<u64>() else {
                    return Response::error(400, "after must be a whole number");
                };
                let wait = match query_value(query, "wait") {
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

    /// Passes a request about the file `name` on to the peer `machine` and returns its answer.
    fn forward(&self, machine: &str, name: &str, rest: &[&str], query: &str) -> Response {
        let Some(own) = &self.machine else {
            return Response::error(404, &format!("no machine named '{machine}' is known"));
        };
        let query: Vec<&str> = query
            .split('&')
            .filter(|pair| !pair.starts_with("machine="))
            .collect();
        let mut url = format!("/peer/replicas/{}", percent_encode(name));
        for part in rest {
            url.push('/');
            url.push_str(&percent_encode(part));
        }
        url.push('?');
        url.push_str(&query.join("&"));
        match own.peers.ask(machine, &url) {
            // Only the two kinds of answer a monitor gives are passed on, so a peer can't make
            // this monitor serve a page of its own to the browser.
            Ok(answer) => match answer.content_type.as_str() {
                JSON => Response::new(answer.status, JSON, answer.body),
                BYTES => Response::new(answer.status, BYTES, answer.body),
                _ => Response::error(502, &format!("{machine} gave an answer of an unknown kind")),
            },
            Err(reason) => Response::error(502, &format!("{machine} can't be reached: {reason}")),
        }
    }

    /// This machine and its peers, each with whether it answers right now.
    fn machines(&self) -> Value {
        let mut machines = vec![json!({
            "name": self.name(),
            "address": "",
            "key": self.machine.as_ref().map_or("", |machine| machine.key.as_str()),
            "local": true,
            "reachable": true,
            "error": null,
        })];
        if let Some(own) = &self.machine {
            let peers = own.peers.list();
            let answers = ask_all(own.peers.as_ref(), &peers, "/peer/hello");
            for (peer, answer) in peers.iter().zip(answers) {
                let error = match answer {
                    Ok(answer) if answer.status == 200 => None,
                    Ok(answer) => Some(format!("it answered with status {}", answer.status)),
                    Err(reason) => Some(reason),
                };
                machines.push(json!({
                    "name": peer.name,
                    "address": peer.address,
                    "key": peer.key.to_string(),
                    "local": false,
                    "reachable": error.is_none(),
                    "error": error,
                }));
            }
        }
        Value::Array(machines)
    }

    /// This machine's files and those of every peer that answers, each marked with the machine
    /// that holds it. A peer that doesn't answer adds nothing here; `machines` says why.
    fn list_everywhere(&self) -> Value {
        let mut entries = self.list();
        if let Some(own) = &self.machine {
            let peers = own.peers.list();
            let answers = ask_all(own.peers.as_ref(), &peers, "/peer/replicas");
            for (peer, answer) in peers.iter().zip(answers) {
                let Ok(answer) = answer else { continue };
                let listed: Option<Vec<Value>> = serde_json::from_slice(&answer.body).ok();
                for mut entry in listed.unwrap_or_default() {
                    // The name of the machine is this monitor's name for it, not what the
                    // peer calls itself: it is what requests for the file are sent back with.
                    if let Some(fields) = entry.as_object_mut() {
                        fields.insert("machine".to_string(), json!(peer.name));
                        entries.push(entry);
                    }
                }
            }
        }
        Value::Array(entries)
    }

    /// Whether `authorization` is `Bearer <token>`. Compared without stopping at the first
    /// difference, so the time taken says nothing about the token.
    fn has_token(&self, authorization: Option<&str>) -> bool {
        let Some(given) = authorization.and_then(|value| value.strip_prefix("Bearer ")) else {
            return false;
        };
        let (given, token) = (given.as_bytes(), self.token.as_bytes());
        let mut difference = given.len() ^ token.len();
        for (a, b) in given.iter().zip(token) {
            difference |= usize::from(a ^ b);
        }
        difference == 0
    }

    /// Every monitored file in the shape the web application lists replicas in. A file that
    /// can't be read (missing, not a graph file, interrupted, held by a run) is listed with the
    /// reason in `error`.
    fn list(&self) -> Vec<Value> {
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
fn kept_of(file: &MonitoredFile) -> Option<Value> {
    let shape = GraphFile::open_read_only(&file.path).ok()?.shape();
    let network = shape.network;
    live::kept(&file.path, &shape)
        .filter(|kept| kept["network"].as_str() == Some(&format!("{network:016x}")))
}

/// A replica's answer as the monitor's own.
fn from_replica(reply: io::Result<Reply>) -> Response {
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

/// Asks every peer for `url` at the same time, so one that is slow or gone costs one timeout,
/// not one per peer. The answers are in the order of `peers`.
fn ask_all(peers: &dyn Peers, list: &[Peer], url: &str) -> Vec<Result<Answer, String>> {
    thread::scope(|scope| {
        let asking: Vec<_> = list
            .iter()
            .map(|peer| scope.spawn(|| peers.ask(&peer.name, url)))
            .collect();
        asking
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|_| Err("asking it failed".to_string()))
            })
            .collect()
    })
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
    let range = match byte_range(graph.shape(), section, first, count) {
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

/// The bytes of `section` that `count` whole records from record `first` on take, in a file of
/// `shape`. Records past the end of the section are left out; more than
/// `MAX_BYTES_PER_REQUEST` is refused with the reason.
pub fn byte_range(
    shape: Shape,
    section: Section,
    first: u64,
    count: u64,
) -> Result<Range<u64>, String> {
    // A synapse record's size follows from the file's dimensions.
    let (records, record_bytes) = match section {
        Section::Nodes => (shape.nodes, NODE_BYTES),
        Section::Edges => (shape.nodes * shape.edges_per_node, shape.edge_bytes()),
        // One record is one node's inbox: a value for each channel.
        Section::Inboxes => (shape.nodes, u64::from(shape.channels) * INBOX_VALUE_BYTES),
    };
    let max_records = MAX_BYTES_PER_REQUEST / record_bytes;
    if count > max_records {
        return Err(format!(
            "at most {max_records} records of this section per request, got {count}"
        ));
    }
    let first = first.min(records);
    let count = count.min(records - first);
    Ok(first * record_bytes..(first + count) * record_bytes)
}

/// The decoded value of `name` in a query string, if it is there.
fn query_value(query: &str, name: &str) -> Option<String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| percent_decode(value))
}

/// Escapes everything but letters, digits, `-`, `.`, `_` and `~` as `%XX`.
fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Decodes `%XX` escapes; an escape that isn't two hex digits is kept as it is.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let escaped = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(byte) => {
                decoded.push(byte);
                at += 3;
            }
            None => {
                decoded.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::format::{Dimensions, Shape, Status};

    const TOKEN: &str = "secret";
    const PORT: u16 = 7700;
    const HOST: &str = "127.0.0.1:7700";

    /// A complete 3 × 2 graph with 2 edges per node: node byte `k` is `k`, edge byte `k` is
    /// `200 - k`.
    fn graph(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        let dimensions = Dimensions::try_new(&[3, 2]).expect("a valid space");
        let shape = Shape::try_new(dimensions, 2).expect("a valid shape");
        let mut file = GraphFile::create_new(&path, shape).expect("create");
        let nodes: Vec<u8> = (0..6 * 17).map(|k| k as u8).collect();
        let edges: Vec<u8> = (0..12 * 10).map(|k| (200 - k) as u8).collect();
        file.write_at(Section::Nodes, 0, &nodes).expect("nodes");
        file.write_at(Section::Edges, 0, &edges).expect("edges");
        file.set_status(Status::Complete).expect("status");
        path
    }

    fn monitor(paths: &[PathBuf]) -> Monitor {
        Monitor::new(
            paths,
            TOKEN.to_string(),
            PORT,
            Some("http://localhost:3000".to_string()),
        )
    }

    fn get(url: &str) -> Request<'_> {
        Request {
            method: Method::Get,
            url,
            host: Some(HOST),
            origin: None,
            authorization: Some("Bearer secret"),
        }
    }

    fn body_json(response: &Response) -> Value {
        serde_json::from_slice(&response.body).expect("a JSON body")
    }

    #[test]
    fn lists_files_with_their_space() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = graph(dir.path(), "g.bin");
        let response = monitor(std::slice::from_ref(&path)).respond(&get("/api/replicas"));
        assert_eq!(response.status, 200);
        let list = body_json(&response);
        assert_eq!(list[0]["name"], "g.bin");
        assert_eq!(list[0]["sizes"], json!([3, 2]));
        assert_eq!(list[0]["edgesPerNode"], 2);
        assert_eq!(list[0]["running"], false);
        assert_eq!(list[0]["error"], Value::Null);
    }

    #[test]
    fn lists_an_unreadable_file_with_the_reason() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("interrupted.bin");
        let dimensions = Dimensions::try_new(&[3, 2]).expect("a valid space");
        // Never marked complete: the status still says "being written".
        GraphFile::create_new(&path, Shape::try_new(dimensions, 2).expect("shape"))
            .expect("create");
        let missing = dir.path().join("missing.bin");
        let list = body_json(&monitor(&[path, missing]).respond(&get("/api/replicas")));
        let reason = list[0]["error"].as_str().expect("a reason");
        assert!(reason.contains("interrupted"), "reason: {reason}");
        assert_eq!(list[0]["sizes"], json!([]));
        assert!(
            list[1]["error"]
                .as_str()
                .expect("a reason")
                .contains("opening")
        );
    }

    #[test]
    fn files_with_the_same_name_are_named_by_path() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir(dir.path().join("a")).expect("folder");
        let first = graph(dir.path(), "g.bin");
        let second = graph(&dir.path().join("a"), "g.bin");
        let monitor = monitor(&[first.clone(), second]);
        let list = body_json(&monitor.respond(&get("/api/replicas")));
        assert_eq!(list[0]["name"], first.display().to_string());

        // The web application sends such a name with its slashes escaped.
        let name = first.display().to_string().replace('/', "%2F");
        let url = format!("/api/replicas/{name}/bytes?section=neurons&first=0&count=1");
        assert_eq!(monitor.respond(&get(&url)).status, 200);
    }

    #[test]
    fn reads_whole_records_of_both_sections() {
        let dir = tempfile::tempdir().expect("tempdir");
        let monitor = monitor(&[graph(dir.path(), "g.bin")]);

        let neurons = monitor.respond(&get(
            "/api/replicas/g.bin/bytes?section=neurons&first=2&count=3",
        ));
        assert_eq!(neurons.status, 200);
        assert_eq!(neurons.content_type, BYTES);
        let expected: Vec<u8> = (2 * 17..5 * 17).map(|k| k as u8).collect();
        assert_eq!(neurons.body, expected);

        let synapses = monitor.respond(&get(
            "/api/replicas/g.bin/bytes?section=synapses&first=11&count=1",
        ));
        let expected: Vec<u8> = (11 * 10..12 * 10).map(|k| (200 - k) as u8).collect();
        assert_eq!(synapses.body, expected);
    }

    #[test]
    fn leaves_out_records_past_the_end() {
        let dir = tempfile::tempdir().expect("tempdir");
        let monitor = monitor(&[graph(dir.path(), "g.bin")]);
        let tail = monitor.respond(&get(
            "/api/replicas/g.bin/bytes?section=neurons&first=4&count=100",
        ));
        assert_eq!(tail.status, 200);
        assert_eq!(tail.body.len(), 2 * 17);
        let past = monitor.respond(&get(
            "/api/replicas/g.bin/bytes?section=neurons&first=6&count=1",
        ));
        assert_eq!((past.status, past.body.len()), (200, 0));
        let far = monitor.respond(&get(
            "/api/replicas/g.bin/bytes?section=synapses&first=18446744073709551615&count=1",
        ));
        assert_eq!((far.status, far.body.len()), (200, 0));
    }

    #[test]
    fn refuses_bad_byte_requests() {
        let dir = tempfile::tempdir().expect("tempdir");
        let monitor = monitor(&[graph(dir.path(), "g.bin")]);
        let status = |url: &str| monitor.respond(&get(url)).status;
        assert_eq!(
            status("/api/replicas/g.bin/bytes?section=neurons&first=0&count=61681"),
            400
        );
        assert_eq!(
            status("/api/replicas/g.bin/bytes?section=neurons&first=0&count=61680"),
            200
        );
        assert_eq!(
            status("/api/replicas/g.bin/bytes?section=neurons&first=-1&count=1"),
            400
        );
        assert_eq!(
            status("/api/replicas/g.bin/bytes?section=neurons&count=1"),
            400
        );
        assert_eq!(
            status("/api/replicas/g.bin/bytes?section=header&first=0&count=1"),
            400
        );
        assert_eq!(
            status("/api/replicas/g.bin/bytes?section=inboxes&first=0&count=1"),
            200
        );
        assert_eq!(
            status("/api/replicas/g.bin/bytes?section=outputs&first=0&count=1"),
            404
        );
        assert_eq!(
            status("/api/replicas/other.bin/bytes?section=neurons&first=0&count=1"),
            404
        );
        assert_eq!(status("/api/replicas/g.bin/delete"), 404);
        assert_eq!(status("/api/nothing"), 404);
    }

    #[test]
    fn a_file_held_by_a_run_is_busy() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = graph(dir.path(), "g.bin");
        let monitor = monitor(std::slice::from_ref(&path));
        let run = GraphFile::open(&path).expect("the run's exclusive lock");
        let url = "/api/replicas/g.bin/bytes?section=neurons&first=0&count=1";
        let busy = monitor.respond(&get(url));
        assert_eq!(busy.status, 409);
        assert!(String::from_utf8_lossy(&busy.body).contains("in use"));
        drop(run);
        assert_eq!(monitor.respond(&get(url)).status, 200);
    }

    #[test]
    fn traffic_of_a_file_is_empty() {
        let dir = tempfile::tempdir().expect("tempdir");
        let monitor = monitor(&[graph(dir.path(), "g.bin")]);
        let traffic = body_json(&monitor.respond(&get("/api/replicas/g.bin/traffic")));
        assert_eq!(traffic, json!({ "samples": [], "peers": [] }));
    }

    #[test]
    fn a_file_nobody_runs_has_no_history_and_no_events() {
        let dir = tempfile::tempdir().expect("tempdir");
        let monitor = monitor(&[graph(dir.path(), "g.bin")]);
        let history = monitor.respond(&get("/api/replicas/g.bin/traffic?history=minutes"));
        assert_eq!(body_json(&history), json!({ "minutes": [] }));
        let hours = monitor.respond(&get("/api/replicas/g.bin/traffic?history=hours"));
        assert_eq!(hours.status, 400);
        let events = monitor.respond(&get("/api/replicas/g.bin/events?after=7"));
        assert_eq!(body_json(&events), json!({ "events": [], "next": 0 }));
        let events = monitor.respond(&get("/api/replicas/g.bin/events"));
        assert_eq!(events.status, 200);
        // A request that waits comes back when the monitor stops.
        assert!(monitor.may_wait("/api/replicas/g.bin/events?after=0&wait=5"));
        assert!(!monitor.may_wait("/api/replicas/g.bin/events?after=0"));
        assert!(!monitor.may_wait("/api/replicas/g.bin/traffic?wait=5"));
        monitor.stop();
        let waited = Instant::now();
        let events = monitor.respond(&get("/api/replicas/g.bin/events?after=0&wait=5"));
        assert_eq!(body_json(&events), json!({ "events": [], "next": 0 }));
        assert!(waited.elapsed() < Duration::from_secs(2), "it waited on");
        let bad = monitor.respond(&get("/api/replicas/g.bin/events?wait=soon"));
        assert_eq!(bad.status, 400);
        let bad = monitor.respond(&get("/api/replicas/g.bin/events?after=x%20status"));
        assert_eq!(bad.status, 400);
    }

    #[test]
    fn the_api_needs_the_token() {
        let monitor = monitor(&[]);
        for authorization in [
            None,
            Some("Bearer wrong"),
            Some("Bearer secre"),
            Some("secret"),
            Some("Bearer secret2"),
        ] {
            let request = Request {
                authorization,
                ..get("/api/replicas")
            };
            assert_eq!(
                monitor.respond(&request).status,
                401,
                "authorization: {authorization:?}"
            );
        }
        assert_eq!(monitor.respond(&get("/api/replicas")).status, 200);
    }

    #[test]
    fn the_page_is_served_without_the_token() {
        let request = Request {
            authorization: None,
            ..get("/?token=secret")
        };
        let response = monitor(&[]).respond(&request);
        assert_eq!(response.status, 200);
        assert_eq!(response.content_type, "text/html; charset=utf-8");
        let missing = Request {
            authorization: None,
            ..get("/no/such/file.js")
        };
        assert_eq!(monitor(&[]).respond(&missing).status, 404);
    }

    #[test]
    fn other_hosts_and_sites_are_refused() {
        let monitor = monitor(&[]);
        for host in [
            None,
            Some("evil.example:7700"),
            Some("127.0.0.1:7701"),
            Some("127.0.0.1"),
        ] {
            let request = Request {
                host,
                ..get("/api/replicas")
            };
            assert_eq!(monitor.respond(&request).status, 403, "host: {host:?}");
        }
        let local = Request {
            host: Some("localhost:7700"),
            ..get("/api/replicas")
        };
        assert_eq!(monitor.respond(&local).status, 200);

        let foreign = Request {
            origin: Some("https://evil.example"),
            ..get("/api/replicas")
        };
        assert_eq!(monitor.respond(&foreign).status, 403);
        let own = Request {
            origin: Some("http://127.0.0.1:7700"),
            ..get("/api/replicas")
        };
        let response = monitor.respond(&own);
        assert_eq!((response.status, response.allow_origin), (200, None));
    }

    #[test]
    fn the_development_origin_may_read_and_ask_first() {
        let monitor = monitor(&[]);
        let origin = Some("http://localhost:3000");
        let read = monitor.respond(&Request {
            origin,
            ..get("/api/replicas")
        });
        assert_eq!(read.status, 200);
        assert_eq!(read.allow_origin.as_deref(), origin);

        // The browser's question before the real request carries no token.
        let ask = Request {
            method: Method::Options,
            origin,
            authorization: None,
            ..get("/api/replicas")
        };
        let answer = monitor.respond(&ask);
        assert_eq!(answer.status, 204);
        assert_eq!(answer.allow_origin.as_deref(), origin);

        let without = Monitor::new(&[], TOKEN.to_string(), PORT, None);
        assert_eq!(
            without
                .respond(&Request {
                    origin,
                    ..get("/api/replicas")
                })
                .status,
            403
        );
    }

    #[test]
    fn only_get_is_answered() {
        let monitor = monitor(&[]);
        let post = Request {
            method: Method::Other,
            ..get("/api/replicas")
        };
        assert_eq!(monitor.respond(&post).status, 405);
        let options = Request {
            method: Method::Options,
            ..get("/api/replicas")
        };
        assert_eq!(monitor.respond(&options).status, 405);
    }

    #[test]
    fn link_carries_port_and_token() {
        assert_eq!(monitor(&[]).link(), "http://127.0.0.1:7700/?token=secret");
    }

    #[test]
    fn percent_decoding() {
        assert_eq!(percent_decode("a%2Fb%20c"), "a/b c");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz%4"), "%zz%4");
        assert_eq!(percent_decode("%C3%A9"), "é");
    }
    /// Peers that live in this process: each name leads to a monitor, to an error, or to an
    /// answer of a kind no monitor gives.
    struct FakePeers {
        monitors: Vec<(&'static str, Monitor)>,
    }

    impl Peers for FakePeers {
        fn list(&self) -> Vec<Peer> {
            let named = self.monitors.iter().map(|(name, _)| *name);
            named
                .chain(["gone", "odd"])
                .map(|name| Peer {
                    name: name.to_string(),
                    address: format!("{name}.example:7701"),
                    key: crate::identity::PublicKey::from_bytes([7; 32]),
                })
                .collect()
        }

        fn ask(&self, name: &str, url: &str) -> Result<Answer, String> {
            if name == "odd" {
                return Ok(Answer {
                    status: 200,
                    content_type: "text/html".to_string(),
                    body: b"<script>".to_vec(),
                });
            }
            let Some((_, monitor)) = self.monitors.iter().find(|(known, _)| *known == name) else {
                return Err("connection refused".to_string());
            };
            let response = monitor.respond_peer(url);
            Ok(Answer {
                status: response.status,
                content_type: response.content_type.to_string(),
                body: response.body,
            })
        }
    }

    /// A monitor named `here` over `own`, with a peer `there` over `theirs`.
    fn linked(own: &[PathBuf], theirs: &[PathBuf]) -> Monitor {
        let peers = FakePeers {
            monitors: vec![("there", monitor(theirs))],
        };
        monitor(own).with_peers(
            "here".to_string(),
            "ed25519:own".to_string(),
            Box::new(peers),
        )
    }

    #[test]
    fn lists_the_files_of_peers_under_their_machine() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (own, theirs) = (
            graph(dir.path(), "own.bin"),
            graph(dir.path(), "their name.bin"),
        );
        let monitor = linked(std::slice::from_ref(&own), std::slice::from_ref(&theirs));
        let list = body_json(&monitor.respond(&get("/api/replicas")));
        let seen: Vec<(&str, &str)> = list
            .as_array()
            .expect("a list")
            .iter()
            .map(|entry| {
                (
                    entry["machine"].as_str().expect("machine"),
                    entry["name"].as_str().expect("name"),
                )
            })
            .collect();
        assert_eq!(seen, [("here", "own.bin"), ("there", "their name.bin")]);
        assert_eq!(list[0]["shard"], 0);
        assert_eq!(list[0]["shardCount"], 1);
        assert_eq!(list[0]["firstNode"], 0);
        assert_eq!(list[0]["nodeCount"], 6);
        assert_eq!(list[0]["network"], "0000000000000000");
    }

    #[test]
    fn passes_requests_for_a_peers_file_on() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (own, theirs) = (
            graph(dir.path(), "own.bin"),
            graph(dir.path(), "their name.bin"),
        );
        let monitor = linked(&[own], &[theirs]);
        let url =
            "/api/replicas/their%20name.bin/bytes?machine=there&section=neurons&first=1&count=1";
        let response = monitor.respond(&get(url));
        assert_eq!(response.status, 200);
        assert_eq!(response.content_type, BYTES);
        assert_eq!(response.body, (17..34).collect::<Vec<u8>>());
        // The peer's own refusals come back as they are.
        let url =
            "/api/replicas/their%20name.bin/bytes?section=outputs&first=0&count=1&machine=there";
        assert_eq!(monitor.respond(&get(url)).status, 404);
        // Without the machine, or with this machine's name, the file is looked for here.
        let local = "/api/replicas/own.bin/bytes?machine=here&section=neurons&first=0&count=1";
        assert_eq!(monitor.respond(&get(local)).status, 200);
        let url = "/api/replicas/their%20name.bin/bytes?section=neurons&first=0&count=1";
        assert_eq!(monitor.respond(&get(url)).status, 404);
    }

    #[test]
    fn a_peer_that_fails_is_reported_and_never_trusted_with_the_page() {
        let dir = tempfile::tempdir().expect("tempdir");
        let own = graph(dir.path(), "own.bin");
        let monitor = linked(&[own], &[]);
        let bytes = |machine: &str| {
            let url = format!(
                "/api/replicas/x.bin/bytes?machine={machine}&section=neurons&first=0&count=1"
            );
            monitor.respond(&get(&url))
        };
        let gone = bytes("gone");
        assert_eq!(gone.status, 502);
        let reason = body_json(&gone)["error"]
            .as_str()
            .expect("a reason")
            .to_string();
        assert!(
            reason.contains("gone can't be reached: connection refused"),
            "{reason}"
        );
        let odd = bytes("odd");
        assert_eq!((odd.status, odd.content_type), (502, JSON));

        let machines = body_json(&monitor.respond(&get("/api/machines")));
        let seen: Vec<(&str, bool)> = machines
            .as_array()
            .expect("a list")
            .iter()
            .map(|machine| {
                (
                    machine["name"].as_str().expect("name"),
                    machine["reachable"].as_bool().expect("reachable"),
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("here", true),
                ("there", true),
                ("gone", false),
                ("odd", true)
            ]
        );
        assert_eq!(machines[0]["local"], true);
        assert_eq!(machines[0]["key"], "ed25519:own");
        assert_eq!(machines[2]["error"], "connection refused");
        // The list goes on without the machine that is gone.
        let list = body_json(&monitor.respond(&get("/api/replicas")));
        assert_eq!(list.as_array().expect("a list").len(), 1);
    }

    #[test]
    fn peers_are_answered_about_own_files_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (own, theirs) = (
            graph(dir.path(), "own.bin"),
            graph(dir.path(), "theirs.bin"),
        );
        let monitor = linked(&[own], &[theirs]);
        let list = body_json(&monitor.respond_peer("/peer/replicas"));
        assert_eq!(
            list.as_array().expect("a list").len(),
            1,
            "peers' files aren't passed on"
        );
        assert_eq!(monitor.respond_peer("/peer/hello").status, 200);
        let url = "/peer/replicas/own.bin/bytes?section=synapses&first=0&count=1";
        assert_eq!(
            monitor.respond_peer(url).body,
            (191..=200).rev().collect::<Vec<u8>>()
        );
        // A peer can't reach further through this machine, nor into the browser's side.
        let url = "/peer/replicas/theirs.bin/bytes?machine=there&section=neurons&first=0&count=1";
        assert_eq!(monitor.respond_peer(url).status, 404);
        assert_eq!(monitor.respond_peer("/api/replicas").status, 404);
        assert_eq!(monitor.respond_peer("/").status, 404);
    }

    #[test]
    fn a_monitor_alone_is_the_machine_local() {
        let dir = tempfile::tempdir().expect("tempdir");
        let own = graph(dir.path(), "own.bin");
        let monitor = monitor(&[own]);
        let machines = body_json(&monitor.respond(&get("/api/machines")));
        assert_eq!(machines.as_array().expect("a list").len(), 1);
        assert_eq!(machines[0]["name"], "local");
        let url = "/api/replicas/own.bin/bytes?machine=elsewhere&section=neurons&first=0&count=1";
        assert_eq!(monitor.respond(&get(url)).status, 404);
    }
}
