//! What a replica exchanged with the others: messages and bytes per peer and kind, in each
//! direction, and the bytes of each of the last seconds for the monitor's page. Bytes are those
//! of the protocol (bodies), not of TLS.

use std::collections::{BTreeMap, VecDeque};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

/// How many seconds of samples are kept and shown.
pub const SAMPLE_SECONDS: u64 = 30;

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

/// The counters of one replica since it started.
#[derive(Clone, Debug, Default)]
pub struct Traffic {
    /// By peer name and kind: what came in and what went out.
    per: BTreeMap<(String, Kind), (Count, Count)>,
    /// The last seconds in which anything was exchanged, oldest first.
    seconds: VecDeque<Second>,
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
    }

    /// As `sent`, at the millisecond `now_ms` since the Unix epoch.
    pub fn sent_at(&mut self, peer: &str, kind: Kind, bytes: usize, now_ms: u64) {
        let key = (peer.to_string(), kind);
        self.per.entry(key).or_default().1.add(bytes);
        let second = self.second(now_ms / 1000);
        second.total.1 += bytes as u64;
        second.per_peer.entry(peer.to_string()).or_default().1 += bytes as u64;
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
mod tests {
    use super::*;

    #[test]
    fn counts_per_peer_kind_and_direction() {
        let mut traffic = Traffic::default();
        traffic.sent("0b", Kind::Vote, 200);
        traffic.sent("0b", Kind::Vote, 200);
        traffic.received("0b", Kind::Batch, 1200);
        traffic.received("1a", Kind::Batch, 24);
        let (received, sent) = traffic.totals();
        assert_eq!((received.messages, received.bytes), (2, 1224));
        assert_eq!((sent.messages, sent.bytes), (2, 400));
    }

    #[test]
    fn the_page_gets_whole_seconds_and_each_peers_last_one() {
        let mut traffic = Traffic::default();
        traffic.received_at("0b", Kind::Batch, 100, 1_000_200);
        traffic.sent_at("0b", Kind::Vote, 40, 1_000_900);
        traffic.received_at("1a", Kind::Batch, 7, 1_002_100);
        traffic.sent_at("1a", Kind::Vote, 9, 1_003_500);
        let peers = [
            PeerRow {
                name: "0b",
                address: "10.0.0.2:7000",
            },
            PeerRow {
                name: "1a",
                address: "10.0.0.3:7000",
            },
            PeerRow {
                name: "1b",
                address: "10.0.0.4:7000",
            },
        ];
        let page = traffic.page(&peers, 1_003_700);
        let samples = page["samples"].as_array().expect("an array of samples");
        assert_eq!(samples.len() as u64, SAMPLE_SECONDS);
        // The last sample is second 1002: second 1003 isn't over.
        assert_eq!(samples[SAMPLE_SECONDS as usize - 1]["second"], 1002);
        assert_eq!(samples[SAMPLE_SECONDS as usize - 1]["inBytes"], 7);
        assert_eq!(samples[SAMPLE_SECONDS as usize - 2]["inBytes"], 0);
        assert_eq!(samples[SAMPLE_SECONDS as usize - 3]["inBytes"], 100);
        assert_eq!(samples[SAMPLE_SECONDS as usize - 3]["outBytes"], 40);
        assert_eq!(page["peers"][0]["inBytes"], 0);
        assert_eq!(page["peers"][0]["lastHeardMs"], 3500);
        assert_eq!(page["peers"][0]["where"], "10.0.0.2:7000");
        assert_eq!(page["peers"][1]["inBytes"], 7);
        assert_eq!(page["peers"][1]["lastHeardMs"], 1600);
        assert_eq!(page["peers"][2]["lastHeardMs"], Value::Null);
    }
}
