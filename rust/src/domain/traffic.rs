//! What a replica exchanged with the others: messages and bytes per peer and kind, in each
//! direction, and for the monitor's page the bytes of each of the last seconds and of each
//! minute of the last day. Bytes are those of the protocol (bodies), not of TLS.

use std::collections::{BTreeMap, VecDeque};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

/// How many seconds of samples are kept and shown.
pub const SAMPLE_SECONDS: u64 = 30;

/// How many minutes of history are kept: a day.
pub const HISTORY_MINUTES: u64 = 24 * 60;

/// What a message on the link carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A replica's tick and state.
    Status,
    /// Votes: pushed, or asked for.
    Vote,
    /// The signals one shard sent another in a tick.
    Batch,
    /// A tick's result taken from another replica: node records and inboxes.
    State,
    /// Hold, stop and abort.
    Control,
    /// Questions passed on for a replica that can't reach the one they are for.
    Relay,
}

/// Messages and bytes in one direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    /// Messages.
    pub messages: u64,
    /// Bytes of their bodies.
    pub bytes: u64,
}

impl Count {
    fn add(&mut self, bytes: usize) {
        self.messages += 1;
        self.bytes += bytes as u64;
    }
}

/// The bytes of one second, in all and by peer: received and sent.
#[derive(Clone, Debug, Default)]
struct Second {
    /// Seconds since the Unix epoch.
    at: u64,
    total: (u64, u64),
    per_peer: BTreeMap<String, (u64, u64)>,
}

/// The bytes of one minute: received and sent.
#[derive(Clone, Copy, Debug, Default)]
struct Minute {
    /// Minutes since the Unix epoch.
    at: u64,
    total: (u64, u64),
}

/// The counters of one replica since it started.
#[derive(Clone, Debug, Default)]
pub struct Traffic {
    /// By peer name and kind: what came in and what went out.
    per: BTreeMap<(String, Kind), (Count, Count)>,
    /// The last seconds in which anything was exchanged, oldest first.
    seconds: VecDeque<Second>,
    /// The minutes of the last day in which anything was exchanged, oldest first.
    minutes: VecDeque<Minute>,
    /// By peer name: the millisecond since the Unix epoch it was last heard from.
    heard: BTreeMap<String, u64>,
}

/// One peer in the monitor's table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerRow<'a> {
    /// The peer's name in the manifest.
    pub name: &'a str,
    /// Its address.
    pub address: &'a str,
}

/// Milliseconds since the Unix epoch.
#[must_use]
pub fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_millis() as u64)
}

impl Traffic {
    /// Counts `bytes` received from `peer`.
    pub fn received(&mut self, peer: &str, kind: Kind, bytes: usize) {
        self.received_at(peer, kind, bytes, now_ms());
    }

    /// Counts `bytes` sent to `peer`.
    pub fn sent(&mut self, peer: &str, kind: Kind, bytes: usize) {
        self.sent_at(peer, kind, bytes, now_ms());
    }

    /// As `received`, at the millisecond `now_ms` since the Unix epoch.
    pub fn received_at(&mut self, peer: &str, kind: Kind, bytes: usize, now_ms: u64) {
        let key = (peer.to_string(), kind);
        self.per.entry(key).or_default().0.add(bytes);
        self.heard.insert(peer.to_string(), now_ms);
        let second = self.second(now_ms / 1000);
        second.total.0 += bytes as u64;
        second.per_peer.entry(peer.to_string()).or_default().0 += bytes as u64;
        self.minute(now_ms / 60_000).total.0 += bytes as u64;
    }

    /// As `sent`, at the millisecond `now_ms` since the Unix epoch.
    pub fn sent_at(&mut self, peer: &str, kind: Kind, bytes: usize, now_ms: u64) {
        let key = (peer.to_string(), kind);
        self.per.entry(key).or_default().1.add(bytes);
        let second = self.second(now_ms / 1000);
        second.total.1 += bytes as u64;
        second.per_peer.entry(peer.to_string()).or_default().1 += bytes as u64;
        self.minute(now_ms / 60_000).total.1 += bytes as u64;
    }

    /// The sample of the second `at`, the newest one kept.
    fn second(&mut self, at: u64) -> &mut Second {
        if self.seconds.back().is_none_or(|last| last.at < at) {
            self.seconds.push_back(Second {
                at,
                ..Second::default()
            });
            while self.seconds.len() as u64 > SAMPLE_SECONDS + 1 {
                self.seconds.pop_front();
            }
        }
        self.seconds.back_mut().expect("just pushed, or was there")
    }

    /// The sample of the minute `at`, the newest one kept.
    fn minute(&mut self, at: u64) -> &mut Minute {
        if self.minutes.back().is_none_or(|last| last.at < at) {
            self.minutes.push_back(Minute {
                at,
                ..Minute::default()
            });
            while self.minutes.len() as u64 > HISTORY_MINUTES + 1 {
                self.minutes.pop_front();
            }
        }
        self.minutes.back_mut().expect("just pushed, or was there")
    }

    /// The longer view of the monitor's page, at the millisecond `now_ms` since the Unix epoch:
    /// the bytes of each whole minute since the first one in which anything was exchanged, the
    /// last `HISTORY_MINUTES` of them at most. Empty until a minute with traffic is over.
    #[must_use]
    pub fn history(&self, now_ms: u64) -> Value {
        // As in `page`, the minute that is still going on is left out.
        self.minutes_through((now_ms / 60_000).saturating_sub(1))
    }

    /// As `history`, with the minute that is going on: what a run keeps for after it ended.
    #[must_use]
    pub fn history_to_keep(&self, now_ms: u64) -> Value {
        self.minutes_through(now_ms / 60_000)
    }

    fn minutes_through(&self, last: u64) -> Value {
        let oldest = last.saturating_sub(HISTORY_MINUTES - 1);
        let mut kept = self.minutes.iter().map(|minute| minute.at);
        let first = kept.find(|&at| at >= oldest);
        let mut minutes: Vec<Value> = Vec::new();
        if let Some(first) = first {
            for at in first..=last {
                let found = self.minutes.iter().find(|minute| minute.at == at);
                let (received, sent) = found.map_or((0, 0), |minute| minute.total);
                minutes.push(json!({ "minute": at, "inBytes": received, "outBytes": sent }));
            }
        }
        json!({ "minutes": minutes })
    }

    /// Takes the minutes of `kept`, a history an earlier run of the file kept, as what came
    /// before this run. Only while this one has counted nothing; what isn't a history is
    /// left out.
    pub fn restore_history(&mut self, kept: &Value) {
        if !self.minutes.is_empty() {
            return;
        }
        for minute in kept["minutes"].as_array().into_iter().flatten() {
            let fields = (
                minute["minute"].as_u64(),
                minute["inBytes"].as_u64(),
                minute["outBytes"].as_u64(),
            );
            let (Some(at), Some(received), Some(sent)) = fields else {
                continue;
            };
            if self.minutes.back().is_some_and(|last| last.at >= at) {
                continue;
            }
            if received > 0 || sent > 0 {
                self.minutes.push_back(Minute {
                    at,
                    total: (received, sent),
                });
            }
        }
        while self.minutes.len() as u64 > HISTORY_MINUTES + 1 {
            self.minutes.pop_front();
        }
    }

    /// Everything received and everything sent.
    #[must_use]
    pub fn totals(&self) -> (Count, Count) {
        let mut totals = (Count::default(), Count::default());
        for (received, sent) in self.per.values() {
            totals.0.messages += received.messages;
            totals.0.bytes += received.bytes;
            totals.1.messages += sent.messages;
            totals.1.bytes += sent.bytes;
        }
        totals
    }

    /// What the monitor's page reads, at the millisecond `now_ms` since the Unix epoch: the
    /// bytes of each of the last `SAMPLE_SECONDS` whole seconds, and for each of `peers` the
    /// bytes of the last of them and how long ago it was heard from (`null` if never).
    #[must_use]
    pub fn page(&self, peers: &[PeerRow<'_>], now_ms: u64) -> Value {
        // The second that is still going on would always look slow: it is left out.
        let last = (now_ms / 1000).saturating_sub(1);
        let of = |at: u64| self.seconds.iter().find(|second| second.at == at);
        let first = last.saturating_sub(SAMPLE_SECONDS - 1);
        let samples: Vec<Value> = (first..=last)
            .map(|at| {
                let (received, sent) = of(at).map_or((0, 0), |second| second.total);
                json!({ "second": at, "inBytes": received, "outBytes": sent })
            })
            .collect();
        let rows: Vec<Value> = peers
            .iter()
            .map(|peer| {
                let (received, sent) = of(last)
                    .and_then(|second| second.per_peer.get(peer.name))
                    .copied()
                    .unwrap_or((0, 0));
                let heard = self.heard.get(peer.name);
                json!({
                    "name": peer.name,
                    "where": peer.address,
                    "inBytes": received,
                    "outBytes": sent,
                    "lastHeardMs": heard.map(|&at| now_ms.saturating_sub(at)),
                })
            })
            .collect();
        json!({ "samples": samples, "peers": rows })
    }
}

#[cfg(test)]
mod tests;
