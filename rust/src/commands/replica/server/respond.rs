//! The answer to one question of another replica.

use std::time::Instant;

use serde_json::{Value, json};

use crate::commands::replica::server::pieces;
use crate::commands::replica::server::relay::RELAY;
use crate::commands::replica::shared::{Shared, State};
use crate::domain::traffic::Kind;
use crate::platform::link::{Answer, Question};

const JSON: &str = "application/json";

pub(super) const BYTES: &str = "application/octet-stream";

impl Shared {
    fn status(&self, state: &State) -> Value {
        json!({
            "manifest": self.manifest_hash(),
            "name": self.own.name,
            "shard": self.own.shard,
            "tick": state.completed,
            "end": state.end,
            "state": state.phase,
            "inputs": self.inputs,
            "next": state.next.as_ref().map(|(hash, _)| hash),
            "nextFrom": state.next.as_ref().map(|(_, from)| from),
        })
    }

    /// Answers one question of another replica.
    pub(super) fn respond(&self, question: &Question) -> Answer {
        let peer = self.name_of(question);
        let (path, query) = question
            .url
            .split_once('?')
            .unwrap_or((question.url.as_str(), ""));
        let number = |name: &str| -> Option<u64> {
            query
                .split('&')
                .filter_map(|pair| pair.split_once('='))
                .find(|(key, _)| *key == name)
                .and_then(|(_, value)| value.parse().ok())
        };
        let (kind, answer) = match (path, &question.body) {
            _ if question.url.starts_with(RELAY) => (
                Kind::Relay,
                self.relay(
                    &peer,
                    &question.url[RELAY.len()..],
                    question.body.as_deref(),
                ),
            ),
            ("/replica/status", None) => {
                (Kind::Status, json_answer(200, &self.status(&self.state())))
            }
            ("/replica/vote", Some(body)) => {
                self.take_votes(body);
                (Kind::Vote, json_answer(200, &json!({ "ok": true })))
            }
            ("/replica/votes", None) => (Kind::Vote, self.votes(number("shard"), number("tick"))),
            ("/replica/batch", None) => (
                Kind::Batch,
                self.batch(
                    number("tick"),
                    number("from"),
                    number("to"),
                    number("offset"),
                    number("length"),
                ),
            ),
            ("/replica/snapshot", None) => {
                let mut state = self.state();
                state.snapshot_wanted = true;
                let tick = state.snapshot.as_ref().map(|snapshot| snapshot.tick);
                (Kind::State, json_answer(200, &json!({ "tick": tick })))
            }
            ("/replica/words", None) => (
                Kind::State,
                self.piece_of_words(number("tick"), number("offset"), number("length")),
            ),
            ("/replica/state", None) => (
                Kind::State,
                self.piece_of_state(query, number("tick"), number("offset"), number("length")),
            ),
            ("/replica/hold", Some(_)) => {
                let mut state = self.state();
                state.hold = Some(Instant::now());
                let tick = state.completed + u64::from(state.in_tick);
                (Kind::Control, json_answer(200, &json!({ "tick": tick })))
            }
            ("/replica/stop", Some(_)) => match number("tick") {
                Some(tick) => {
                    let mut state = self.state();
                    // Two replicas may stop the run at once: everyone takes the higher tick.
                    state.stop_at = Some(state.stop_at.map_or(tick, |at| at.max(tick)));
                    if let Some(shard) = number("outgrown") {
                        let shard = u32::try_from(shard).unwrap_or(u32::MAX);
                        state.outgrew.get_or_insert(shard);
                    }
                    state.hold = None;
                    (Kind::Control, json_answer(200, &json!({ "ok": true })))
                }
                None => (Kind::Control, error_answer(400, "stop takes a tick")),
            },
            ("/replica/abort", Some(body)) => {
                let reason = String::from_utf8_lossy(body).into_owned();
                self.state()
                    .aborted
                    .get_or_insert(format!("replica {peer} stopped the run: {reason}"));
                (Kind::Control, json_answer(200, &json!({ "ok": true })))
            }
            _ => (Kind::Control, error_answer(404, "no such request")),
        };
        let mut state = self.state();
        let asked = question.body.as_ref().map_or(0, Vec::len);
        state.traffic.received(&peer, kind, asked);
        state.traffic.sent(&peer, kind, answer.body.len());
        drop(state);
        self.changed.notify_all();
        answer
    }

    fn votes(&self, shard: Option<u64>, tick: Option<u64>) -> Answer {
        let (Some(shard), Some(tick)) = (shard, tick) else {
            return error_answer(400, "votes takes a shard and a tick");
        };
        let state = self.state();
        let mut body: Vec<u8> = Vec::new();
        for vote in state.tally.votes(shard as u32, tick) {
            body.extend(vote.encode());
        }
        Answer {
            status: 200,
            content_type: BYTES.to_string(),
            body,
        }
    }

    fn batch(
        &self,
        tick: Option<u64>,
        from: Option<u64>,
        to: Option<u64>,
        offset: Option<u64>,
        length: Option<u64>,
    ) -> Answer {
        let (Some(tick), Some(from), Some(to), Some(offset), Some(length)) =
            (tick, from, to, offset, length)
        else {
            return error_answer(400, "batch takes tick, from, to, offset and length");
        };
        let held = self
            .state()
            .batches
            .get(&(tick, from as u32, to as u32))
            .cloned();
        match held {
            Some(batch) => pieces::piece(&batch, offset, length),
            None => error_answer(404, "that batch isn't held here"),
        }
    }
}

fn json_answer(status: u16, value: &Value) -> Answer {
    Answer {
        status,
        content_type: JSON.to_string(),
        body: value.to_string().into_bytes(),
    }
}

pub(super) fn error_answer(status: u16, message: &str) -> Answer {
    json_answer(status, &json!({ "error": message }))
}
