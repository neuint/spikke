//! What a replica answers the monitor of its machine (`engine/live`). Read-only.

use std::sync::{Arc, PoisonError};
use std::time::Instant;

use serde_json::json;

use crate::commands::replica::shared::{About, Shared, View};
use crate::commands::replica::timing::{VIEW_WAIT, WAIT};
use crate::domain::traffic::{self, PeerRow};
use crate::engine::chunk_processor::OUTPUT_BYTES;
use crate::engine::graph_file::Section;
use crate::engine::live::{self, Reply};
use crate::platform::size;

impl Shared {
    /// Answers one request of the monitor on this machine (`engine/live`). Nothing here changes
    /// the run: the one thing a request leaves behind is the wish for a view.
    pub fn live(&self, request: &str, about: &About) -> Reply {
        let words: Vec<&str> = request.split(' ').collect();
        match words.as_slice() {
            ["status"] => {
                let state = self.state();
                let shape = self.shape;
                let status = json!({
                    "replica": self.own.name,
                    "network": format!("{:016x}", shape.network),
                    "shard": shape.shard.index(),
                    "shardCount": shape.shard.count(),
                    "firstNode": shape.first_node,
                    "nodeCount": shape.nodes,
                    "sizes": shape.dimensions.used_sizes(),
                    "edgesPerNode": shape.edges_per_node,
                    "channels": shape.channels,
                    "tier": about.tier,
                    "adapter": about.adapter,
                    "tick": state.completed,
                    "end": state.end,
                    "state": page_state(state.phase),
                });
                Reply::json(200, &status)
            }
            ["traffic"] => {
                let peers = self.manifest().peers_of(&self.own.name);
                let rows: Vec<PeerRow<'_>> = peers
                    .iter()
                    .map(|peer| PeerRow {
                        name: &peer.name,
                        address: &peer.address,
                    })
                    .collect();
                Reply::json(200, &self.state().traffic.page(&rows, traffic::now_ms()))
            }
            ["traffic", "history"] => {
                Reply::json(200, &self.state().traffic.history(traffic::now_ms()))
            }
            ["events", after] => match after.parse::<u64>() {
                Ok(after) => Reply::json(200, &self.state().events.page(after)),
                Err(_) => Reply::error(400, "after must be a whole number"),
            },
            ["bytes", "outputs", first, count] => {
                let (Ok(first), Ok(count)) = (first.parse::<u64>(), count.parse::<u64>()) else {
                    return Reply::error(400, "first and count must be whole numbers");
                };
                if count > live::MAX_BYTES_PER_REQUEST / OUTPUT_BYTES {
                    return Reply::error(400, "too many outputs for one request");
                }
                let first = first.min(self.shape.nodes);
                let end = first + count.min(self.shape.nodes - first);
                let range = size::to_usize_range(&(first * OUTPUT_BYTES..end * OUTPUT_BYTES));
                match self.view() {
                    Some(view) => match &view.outputs {
                        Some(outputs) => Reply::bytes(outputs[range].to_vec()),
                        None => Reply::error(
                            404,
                            "no outputs: this replica didn't compute its latest tick (none ran \
                             yet, or it took the result from another replica)",
                        ),
                    },
                    None => Reply::error(
                        409,
                        "the replica is inside a tick: its records can be read between two ticks",
                    ),
                }
            }
            ["bytes", section, first, count] => {
                let section = match *section {
                    "nodes" => Section::Nodes,
                    "edges" => Section::Edges,
                    "inboxes" => Section::Inboxes,
                    _ => return Reply::error(400, "no such section"),
                };
                let (Ok(first), Ok(count)) = (first.parse::<u64>(), count.parse::<u64>()) else {
                    return Reply::error(400, "first and count must be whole numbers");
                };
                let range = match live::byte_range(self.shape, section, first, count) {
                    Ok(range) => size::to_usize_range(&range),
                    Err(reason) => return Reply::error(400, &reason),
                };
                match self.view() {
                    Some(view) if section == Section::Nodes => {
                        Reply::bytes(view.nodes[range].to_vec())
                    }
                    Some(view) if section == Section::Edges => {
                        Reply::bytes(view.edges[range].to_vec())
                    }
                    Some(view) => Reply::bytes(view.inboxes[range].to_vec()),
                    None => Reply::error(
                        409,
                        "the replica is inside a tick: its records can be read between two ticks",
                    ),
                }
            }
            _ => Reply::error(400, "no such request"),
        }
    }

    /// The view of the shard for the monitor: one the main thread made or confirmed after this
    /// call, or if it is busy for `VIEW_WAIT`, the last one it made.
    fn view(&self) -> Option<Arc<View>> {
        let asked = Instant::now();
        let mut state = self.state();
        loop {
            state.view_wanted = Some(Instant::now());
            let fresh = state.view_checked.is_some_and(|checked| checked >= asked);
            if fresh || asked.elapsed() > VIEW_WAIT {
                return state.view.clone();
            }
            state = self
                .changed
                .wait_timeout(state, WAIT)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

/// A replica's phase as the monitor's page names states.
fn page_state(phase: &str) -> &'static str {
    match phase {
        "computing" => "computing",
        "waiting for a quorum" => "waiting_for_quorum",
        "at the barrier" => "at_barrier",
        "catching up" => "catching_up",
        "holding" => "holding",
        "writing its file" => "writing",
        "finished" => "finished",
        _ => "starting",
    }
}
