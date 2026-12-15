//! Passing a question on for a replica that can't reach another, through at most
//! `MAX_RELAYS` replicas.

use std::time::Instant;

use crate::commands::replica::server::respond;
use crate::commands::replica::shared::Shared;
use crate::commands::replica::timing::DOWN_FOR;
use crate::domain::traffic::Kind;
use crate::platform::link::Answer;

/// What a question for another replica starts with when a third one is asked to pass it on:
/// then the name of the replica it is for, then the question.
pub const RELAY: &str = "/replica/relay/";

/// The most replicas that pass one question on, one after the other: the replica that asks,
/// three in between, and the one the question is for. A bound on what one question can cost;
/// a way that needs more hops than this is not looked for.
const MAX_RELAYS: usize = 3;

impl Shared {
    /// Passes a question of the replica `sender` on to the replica `rest` names
    /// (`NAME/replica/…`, or `NAME/via/A,B/replica/…` when it already went through others: the
    /// replica that asked first, then those that passed it on) and gives back its answer as it
    /// came. If `NAME` doesn't answer here, the question is passed on to a replica it hasn't
    /// been through, until [`MAX_RELAYS`] replicas have passed it on. What comes back is no more
    /// believed by the asker than any answer: votes are signed, and batches and results are
    /// compared with the committed votes. 502 if nothing from here reaches `NAME`.
    pub(super) fn relay(&self, sender: &str, rest: &str, body: Option<&[u8]>) -> Answer {
        const FORM: &str = "a relayed question is /replica/relay/NAME[/via/A,B]/replica/…";
        let Some((to, inner)) = rest.split_once('/') else {
            return respond::error_answer(400, FORM);
        };
        // Where the question has been: who asked it first, then every replica that passed it
        // on. What the sender says counts for no more than avoiding a loop: the count below
        // bounds the way of a question whatever it says.
        let (mut path, inner): (Vec<&str>, String) = match inner.strip_prefix("via/") {
            Some(rest) => {
                let Some((names, inner)) = rest.split_once('/') else {
                    return respond::error_answer(400, FORM);
                };
                (names.split(',').collect(), format!("/{inner}"))
            }
            None => (Vec::new(), format!("/{inner}")),
        };
        if !inner.starts_with("/replica/") || inner.starts_with(RELAY) {
            return respond::error_answer(400, "only a question of a replica is passed on");
        }
        let manifest = self.manifest();
        let known = |name: &str| manifest.replica_named(name).is_some();
        if to == self.own.name || !known(to) || !path.iter().all(|name| known(name)) {
            return respond::error_answer(404, "no such replica to pass the question on to");
        }
        if !path.contains(&sender) {
            path.push(sender);
        }
        if path.len() > MAX_RELAYS {
            return respond::error_answer(400, "the question was passed on too many times");
        }
        let sent = body.map_or(0, <[u8]>::len);
        let fresh = |since: &Instant| since.elapsed() < DOWN_FOR;
        // A replica that didn't answer a moment ago is not tried for every question, and
        // neither are the others once none of them reached it.
        let (lost, no_way) = {
            let state = self.state();
            (
                state.unreachable.get(to).is_some_and(fresh),
                state.no_way.get(to).is_some_and(fresh),
            )
        };
        if no_way {
            return respond::error_answer(502, "nothing from here reaches the replica either");
        }
        if !lost {
            if let Ok(answer) = self.direct(to, &inner, body) {
                let mut state = self.state();
                state.unreachable.remove(to);
                state.relayed += 1;
                state.traffic.sent(to, Kind::Relay, sent);
                state.traffic.received(to, Kind::Relay, answer.body.len());
                return answer;
            }
            self.state()
                .unreachable
                .insert(to.to_string(), Instant::now());
        }
        // Not from here: through a replica the question hasn't been to, if it may go further.
        if path.len() < MAX_RELAYS {
            let own = self.own.name.as_str();
            let onward = format!("{RELAY}{to}/via/{},{own}{inner}", path.join(","));
            for next in &manifest.replicas {
                let name = next.name.as_str();
                if name == own || name == to || path.contains(&name) {
                    continue;
                }
                if self.state().unreachable.get(name).is_some_and(fresh) {
                    continue;
                }
                match self.direct(name, &onward, body) {
                    // 502 is that replica's own word for "not from here either".
                    Ok(answer) if answer.status == 502 => {}
                    Ok(answer) => {
                        let mut state = self.state();
                        state.relayed += 1;
                        state.relayed_further += 1;
                        state.traffic.sent(name, Kind::Relay, sent);
                        state.traffic.received(name, Kind::Relay, answer.body.len());
                        return answer;
                    }
                    Err(_) => {
                        self.state()
                            .unreachable
                            .insert(name.to_string(), Instant::now());
                    }
                }
            }
        }
        self.state().no_way.insert(to.to_string(), Instant::now());
        respond::error_answer(502, "nothing from here reaches the replica either")
    }
}
