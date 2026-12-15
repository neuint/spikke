//! The other monitors: their files listed next to this machine's, requests for them passed
//! on, and what a peer is answered (`/peer/…`, this machine's own files only).

use std::thread;

use serde_json::{Value, json};

use crate::commands::monitor::http::{self, BYTES, JSON, Response};
use crate::commands::monitor::service::Monitor;
use crate::platform::link::{Answer, Link, Peer};

/// The other monitors a monitor can ask.
pub trait Peers: Sync {
    /// The peers, in a fixed order.
    fn list(&self) -> Vec<Peer>;

    /// Asks the peer named `name` for `url`; the error says why no answer came.
    fn ask(&self, name: &str, url: &str) -> Result<Answer, String>;
}

impl Monitor {
    /// Answers a peer's question, which arrived over the encrypted link from a machine that
    /// proved a listed key: about this machine's own files only.
    #[must_use]
    pub fn respond_peer(&self, url: &str) -> Response {
        let (path, query) = url.split_once('?').unwrap_or((url, ""));
        let Some(peer_path) = path.strip_prefix("/peer/") else {
            return Response::error(404, "no such request");
        };
        let parts: Vec<String> = peer_path.split('/').map(http::percent_decode).collect();
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        match parts.as_slice() {
            ["hello"] => Response::json(200, &json!({ "ok": true })),
            ["replicas"] => Response::json(200, &Value::Array(self.list())),
            ["replicas", name, rest @ ..] => self.local(name, rest, query),
            _ => Response::error(404, "no such request"),
        }
    }

    /// Passes a request about the file `name` on to the peer `machine` and returns its answer.
    pub(super) fn forward(
        &self,
        machine: &str,
        name: &str,
        rest: &[&str],
        query: &str,
    ) -> Response {
        let Some(own) = &self.machine else {
            return Response::error(404, &format!("no machine named '{machine}' is known"));
        };
        let query: Vec<&str> = query
            .split('&')
            .filter(|pair| !pair.starts_with("machine="))
            .collect();
        let mut url = format!("/peer/replicas/{}", http::percent_encode(name));
        for part in rest {
            url.push('/');
            url.push_str(&http::percent_encode(part));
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
    pub(super) fn machines(&self) -> Value {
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
    pub(super) fn list_everywhere(&self) -> Value {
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

impl Peers for Link {
    fn list(&self) -> Vec<Peer> {
        self.peers().cloned().collect()
    }

    fn ask(&self, name: &str, url: &str) -> Result<Answer, String> {
        Link::ask(self, name, url)
    }
}

#[cfg(test)]
mod tests;
