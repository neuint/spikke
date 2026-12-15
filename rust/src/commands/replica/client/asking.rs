//! `Client`: who is asked, directly or through others, and who is left alone for a while.

use std::collections::HashMap;
use std::time::Instant;

use crate::commands::replica::server::RELAY;
use crate::commands::replica::shared::Shared;
use crate::commands::replica::timing::DOWN_FOR;
use crate::domain::events;
use crate::domain::manifest::Replica;
use crate::domain::traffic::Kind;
use crate::platform::link::Answer;

/// This replica's side of the questions: who is asked, who is left alone for a while, and what
/// came of it.
pub struct Client<'a> {
    pub shared: &'a Shared,
    /// Replicas that didn't answer, and since when.
    pub down: HashMap<String, Instant>,
    /// By replica that can't be reached from here: the replica that last passed a question on
    /// to it.
    pub via: HashMap<String, String>,
    /// Replicas no other replica reached either, and since when.
    pub lost: HashMap<String, Instant>,
    /// The longest lists taken from another replica: the most the run planned for them
    /// (`plan::lists_bound`), or for `spikke sync` its RAM budget. A peer names the length of
    /// the lists it serves, and nothing longer is downloaded ([`lists_length`]).
    pub lists_bound: u64,
    /// The tick and the length of the last committed lists a replica named past `lists_bound`.
    pub past_bound: Option<(u64, u64)>,
}

impl<'a> Client<'a> {
    /// A client that has asked nothing yet, and takes lists of at most `lists_bound` bytes.
    pub fn new(shared: &'a Shared, lists_bound: u64) -> Self {
        Client {
            shared,
            down: HashMap::new(),
            via: HashMap::new(),
            lost: HashMap::new(),
            lists_bound,
            past_bound: None,
        }
    }
}

impl Client<'_> {
    fn is_down(&self, peer: &str) -> bool {
        self.down
            .get(peer)
            .is_some_and(|since| since.elapsed() < DOWN_FOR)
    }

    fn count(
        &mut self,
        peer: &str,
        kind: Kind,
        sent: usize,
        answer: Result<Answer, String>,
    ) -> Option<Answer> {
        match answer {
            Ok(answer) => {
                self.down.remove(peer);
                let mut state = self.shared.state();
                state.traffic.sent(peer, kind, sent);
                state.traffic.received(peer, kind, answer.body.len());
                Some(answer)
            }
            Err(_) => {
                self.down.insert(peer.to_string(), Instant::now());
                None
            }
        }
    }

    /// Asks `peer`; `None` if it didn't answer, now or a moment ago, directly or through
    /// another replica.
    pub fn ask(&mut self, peer: &str, kind: Kind, url: &str) -> Option<Answer> {
        self.exchange(peer, kind, url, None)
    }

    pub fn send(&mut self, peer: &str, kind: Kind, url: &str, body: &[u8]) -> Option<Answer> {
        self.exchange(peer, kind, url, Some(body))
    }

    fn exchange(
        &mut self,
        peer: &str,
        kind: Kind,
        url: &str,
        body: Option<&[u8]>,
    ) -> Option<Answer> {
        if !self.is_down(peer) {
            let answer = self.shared.direct(peer, url, body);
            if let Some(answer) = self.count(peer, kind, body.map_or(0, <[u8]>::len), answer) {
                self.via.remove(peer);
                return Some(answer);
            }
        }
        self.through_relay(peer, kind, url, body)
    }

    /// Asks `peer`, which doesn't answer here, through another replica: the one that reached
    /// it last, then each of the others. `None` if none of them reaches it either; then no
    /// relay is tried again for a moment.
    fn through_relay(
        &mut self,
        peer: &str,
        kind: Kind,
        url: &str,
        body: Option<&[u8]>,
    ) -> Option<Answer> {
        if self
            .lost
            .get(peer)
            .is_some_and(|since| since.elapsed() < DOWN_FOR)
        {
            return None;
        }
        let question = format!("{RELAY}{peer}{url}");
        let mut relays: Vec<String> = self.via.get(peer).cloned().into_iter().collect();
        for other in self.peers_for(self.shared.own.shard) {
            if other != peer && !relays.contains(&other) {
                relays.push(other);
            }
        }
        for relay in relays {
            if self.is_down(&relay) {
                continue;
            }
            let answer = self.shared.direct(&relay, &question, body);
            let sent = body.map_or(0, <[u8]>::len);
            let Some(answer) = self.count(&relay, kind, sent, answer) else {
                continue;
            };
            // 502 is the relay's own word for "it doesn't answer here either".
            if answer.status == 502 {
                continue;
            }
            if self.via.insert(peer.to_string(), relay.clone()).as_ref() != Some(&relay) {
                let text =
                    format!("replica {peer} can't be reached from here: asking it through {relay}");
                self.shared.note(events::Kind::Members, &text);
            }
            self.shared.state().through_relays += 1;
            return Some(answer);
        }
        self.via.remove(peer);
        self.lost.insert(peer.to_string(), Instant::now());
        None
    }

    /// The names of every other replica: first those of `shard`, then the rest, who may pass
    /// on what they hold.
    pub fn peers_for(&self, shard: u32) -> Vec<String> {
        let own = &self.shared.own.name;
        let manifest = self.shared.manifest();
        let others = manifest.replicas.iter().filter(|r| r.name != *own);
        let (first, rest): (Vec<&Replica>, Vec<&Replica>) = others.partition(|r| r.shard == shard);
        first
            .into_iter()
            .chain(rest)
            .map(|replica| replica.name.clone())
            .collect()
    }
}
