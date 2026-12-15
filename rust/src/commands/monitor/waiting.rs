//! Requests for events that wait for one to happen: how long, how many at once, and the
//! answer.

use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::commands::monitor::http::{self, Response};
use crate::commands::monitor::own_files;
use crate::commands::monitor::service::{Monitor, MonitoredFile};
use crate::domain::events::Events;
use crate::engine::live;

/// The longest a request for events may wait for one to happen, in seconds: well below the
/// link's own patience, so an answer passed on by a peer still arrives.
pub const MAX_WAIT_SECONDS: u64 = 5;

/// How many requests may wait for events at once; one more is answered at once.
pub const MAX_WAITING: usize = 16;

/// How often a waiting request looks for new events.
const WAIT_POLL: Duration = Duration::from_millis(200);

impl Monitor {
    /// Whether the answer to `url` may take a while: a request for events that says how long
    /// it waits for one. The HTTP loop answers such a request on a thread of its own.
    #[must_use]
    pub fn may_wait(&self, url: &str) -> bool {
        let (path, query) = url.split_once('?').unwrap_or((url, ""));
        path.ends_with("/events")
            && http::query_value(query, "wait").is_some()
            && self.waiting.load(Ordering::SeqCst) < MAX_WAITING
    }

    /// The events of `file` from number `after` on: from the run that holds it, or what its
    /// last run kept. With `wait`, the answer comes when there is an event to tell, or after
    /// that long.
    pub(super) fn events(&self, file: &MonitoredFile, after: u64, wait: Duration) -> Response {
        let ask = || match live::ask(&file.path, &format!("events {after}")) {
            Some(reply) => own_files::from_replica(reply),
            None => {
                let mut events = Events::default();
                if let Some(kept) = own_files::kept_of(file) {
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
}
