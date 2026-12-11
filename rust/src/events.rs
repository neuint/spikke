//! What happened in a run, for the monitor's page: a short list of the latest events, each with
//! a number that only grows, so the page asks for those after the last one it has. Kept in
//! memory for as long as the run goes on; never written anywhere.

use std::collections::VecDeque;

use serde_json::{Value, json};

use crate::traffic;

/// How many events a run keeps: older ones are forgotten.
pub const KEPT_EVENTS: usize = 500;

/// What an event is about. The page gives each kind its own colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The run goes as it should: it started, wrote its file, ended.
    Run,
    /// Something went another way than computing a tick and agreeing on it: a result taken from
    /// the group, a tick computed again, an answer left out.
    Warning,
    /// The replicas of the run: one joins or leaves, the manifest changes.
    Members,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Run => "run",
            Kind::Warning => "warning",
            Kind::Members => "members",
        }
    }
}

#[derive(Clone, Debug)]
struct Event {
    number: u64,
    /// Milliseconds since the Unix epoch.
    at_ms: u64,
    /// The tick count of the run when it happened.
    tick: u64,
    kind: Kind,
    text: String,
}

/// The latest events of one run.
#[derive(Clone, Debug, Default)]
pub struct Events {
    /// The number the next event gets: how many there were so far.
    next: u64,
    list: VecDeque<Event>,
}

impl Events {
    /// Adds an event that happened now, at tick count `tick`.
    pub fn add(&mut self, kind: Kind, tick: u64, text: String) {
        self.add_at(kind, tick, text, traffic::now_ms());
    }

    /// As `add`, at the millisecond `at_ms` since the Unix epoch.
    pub fn add_at(&mut self, kind: Kind, tick: u64, text: String, at_ms: u64) {
        self.list.push_back(Event {
            number: self.next,
            at_ms,
            tick,
            kind,
            text,
        });
        self.next += 1;
        while self.list.len() > KEPT_EVENTS {
            self.list.pop_front();
        }
    }

    /// What the monitor's page reads: the kept events with a number of `after` or more, oldest
    /// first, and `next`, the number to ask with the next time.
    #[must_use]
    pub fn page(&self, after: u64) -> Value {
        let events: Vec<Value> = self
            .list
            .iter()
            .filter(|event| event.number >= after)
            .map(|event| {
                json!({
                    "number": event.number,
                    "atMs": event.at_ms,
                    "tick": event.tick,
                    "kind": event.kind.name(),
                    "text": event.text,
                })
            })
            .collect();
        json!({ "events": events, "next": self.next })
    }
}

/// The page of a file nobody runs: nothing happens to it.
#[must_use]
pub fn empty_page() -> Value {
    Events::default().page(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_gets_the_events_after_the_ones_it_has() {
        let mut events = Events::default();
        events.add_at(Kind::Run, 0, "started".to_string(), 1000);
        events.add_at(Kind::Warning, 3, "outvoted".to_string(), 2000);
        let all = events.page(0);
        assert_eq!(all["next"], 2);
        assert_eq!(all["events"].as_array().map(Vec::len), Some(2));
        assert_eq!(all["events"][1]["kind"], "warning");
        assert_eq!(all["events"][1]["tick"], 3);
        assert_eq!(all["events"][1]["atMs"], 2000);
        let new = events.page(1);
        assert_eq!(new["events"].as_array().map(Vec::len), Some(1));
        assert_eq!(new["events"][0]["text"], "outvoted");
        assert_eq!(events.page(2)["events"], json!([]));
    }

    #[test]
    fn old_events_are_forgotten_and_numbers_go_on() {
        let mut events = Events::default();
        for tick in 0..KEPT_EVENTS as u64 + 10 {
            events.add_at(Kind::Run, tick, String::new(), tick);
        }
        let page = events.page(0);
        let list = page["events"].as_array().expect("an array of events");
        assert_eq!(list.len(), KEPT_EVENTS);
        assert_eq!(list[0]["number"], 10);
        assert_eq!(page["next"], KEPT_EVENTS as u64 + 10);
        assert_eq!(empty_page(), json!({ "events": [], "next": 0 }));
    }
}
