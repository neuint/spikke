//! Answering the monitor from what the run kept: status, traffic, events and records.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};
use std::thread;
use std::time::Instant;

use serde_json::json;

use crate::domain::plan::Tier;
use crate::domain::traffic::{self, Traffic};
use crate::engine::chunk_processor::OUTPUT_BYTES;
use crate::engine::graph_file::Section;
use crate::engine::live::{self, Reply};
use crate::engine::watch::view::{LOOK_EVERY, Phase, View, WAIT_FOR};
use crate::engine::watch::watcher::Watch;

impl Watch {
    /// The view for a request: one made or confirmed after the request came, or if the run is
    /// inside a longer tick, the last one.
    fn view(&self) -> Option<Arc<View>> {
        let asked = Instant::now();
        let mut state = self.state();
        loop {
            state.wanted = Some(Instant::now());
            let fresh = state.checked.is_some_and(|checked| checked >= asked);
            if fresh || asked.elapsed() > WAIT_FOR {
                return state.view.clone();
            }
            state = self
                .changed
                .wait_timeout(state, LOOK_EVERY)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Answers one request of the monitor.
    fn answer(&self, request: &str) -> Reply {
        let words: Vec<&str> = request.split(' ').collect();
        match words.as_slice() {
            ["status"] => {
                let state = self.state();
                let shape = self.shape;
                let phase = match state.phase {
                    Phase::Starting => "starting",
                    Phase::Computing => "computing",
                    Phase::Writing => "writing",
                };
                Reply::json(
                    200,
                    &json!({
                        "replica": null,
                        "network": format!("{:016x}", shape.network),
                        "shard": shape.shard.index(),
                        "shardCount": shape.shard.count(),
                        "firstNode": shape.first_node,
                        "nodeCount": shape.nodes,
                        "sizes": shape.dimensions.used_sizes(),
                        "edgesPerNode": shape.edges_per_node,
                        "channels": shape.channels,
                        "tier": self.tier.to_string(),
                        "adapter": self.adapter,
                        "tick": state.tick,
                        "end": self.end,
                        "state": phase,
                    }),
                )
            }
            // A run of one process talks to nobody.
            ["traffic"] => Reply::json(200, &Traffic::default().page(&[], traffic::now_ms())),
            ["traffic", "history"] => {
                Reply::json(200, &Traffic::default().history(traffic::now_ms()))
            }
            ["events", after] => match after.parse::<u64>() {
                Ok(after) => Reply::json(200, &self.state().events.page(after)),
                Err(_) => Reply::error(400, "after must be a whole number"),
            },
            ["bytes", section, first, count] => {
                let (Ok(first), Ok(count)) = (first.parse::<u64>(), count.parse::<u64>()) else {
                    return Reply::error(400, "first and count must be whole numbers");
                };
                self.bytes(section, first, count)
            }
            _ => Reply::error(400, "no such request"),
        }
    }

    fn bytes(&self, section: &str, first: u64, count: u64) -> Reply {
        let shape = self.shape;
        let range = match section {
            "outputs" => {
                if count > live::MAX_BYTES_PER_REQUEST / OUTPUT_BYTES {
                    return Reply::error(400, "too many outputs for one request");
                }
                let first = first.min(shape.nodes);
                let end = first + count.min(shape.nodes - first);
                Ok(first * OUTPUT_BYTES..end * OUTPUT_BYTES)
            }
            "nodes" => live::byte_range(shape, Section::Nodes, first, count),
            "edges" => live::byte_range(shape, Section::Edges, first, count),
            "inboxes" => live::byte_range(shape, Section::Inboxes, first, count),
            _ => return Reply::error(400, "no such section"),
        };
        let range = match range {
            Ok(range) => range.start as usize..range.end as usize,
            Err(reason) => return Reply::error(400, &reason),
        };
        if self.tier == Tier::File {
            return Reply::error(
                409,
                "this run is in the file tier: its records are in the file, which can be read \
                 when the run has ended",
            );
        }
        let Some(view) = self.view() else {
            return Reply::error(
                409,
                "the run is inside a tick: its records can be read between two ticks",
            );
        };
        match section {
            "nodes" => Reply::bytes(view.nodes[range].to_vec()),
            "edges" => Reply::bytes(view.edges[range].to_vec()),
            "inboxes" => Reply::bytes(view.inboxes[range].to_vec()),
            _ => match &view.outputs {
                Some(outputs) => Reply::bytes(outputs[range].to_vec()),
                None => Reply::error(404, "no outputs: no tick ran yet"),
            },
        }
    }
}

/// Runs `body` while the monitor's requests about `watches` are answered, each on a thread of
/// its own, and returns what `body` returns.
pub fn serving<T>(watches: &[&Watch], body: impl FnOnce() -> T) -> T {
    let stop = AtomicBool::new(false);
    thread::scope(|scope| {
        for watch in watches {
            if let Some(listener) = &watch.listener {
                let stop = &stop;
                scope.spawn(move || listener.serve(stop, |request| watch.answer(request)));
            }
        }
        let result = body();
        stop.store(true, Ordering::SeqCst);
        result
    })
}
