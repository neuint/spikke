//! Downloads in pieces: a batch, the results the group holds, and the digest words of one.

use std::sync::Arc;

use serde_json::Value;

use crate::commands::replica::client::asking::Client;
use crate::commands::replica::server::PIECE_BYTES;
use crate::commands::replica::words;
use crate::domain::digest;
use crate::domain::events;
use crate::domain::traffic::Kind;
use crate::domain::vote::{Batch, Vote};
use crate::platform::error;

impl Client<'_> {
    /// Downloads `total` bytes from `peer` in pieces; `url` is the question without offset and
    /// length. `None` if the peer doesn't give all of it.
    pub(super) fn download(
        &mut self,
        peer: &str,
        kind: Kind,
        url: &str,
        total: usize,
    ) -> Option<Vec<u8>> {
        self.download_from(peer, kind, url, 0, total)
    }

    /// [`Client::download`] of the `total` bytes from byte `start` on.
    pub(super) fn download_from(
        &mut self,
        peer: &str,
        kind: Kind,
        url: &str,
        start: usize,
        total: usize,
    ) -> Option<Vec<u8>> {
        // What comes is held as it comes: a size a peer named is never reserved whole.
        let mut bytes: Vec<u8> = Vec::with_capacity(total.min(PIECE_BYTES));
        while bytes.len() < total {
            let length = (total - bytes.len()).min(PIECE_BYTES);
            let question = format!("{url}&offset={}&length={length}", start + bytes.len());
            let answer = self.ask(peer, kind, &question)?;
            if answer.status != 200 || answer.body.len() != length {
                return None;
            }
            bytes.extend_from_slice(&answer.body);
        }
        Some(bytes)
    }

    /// Takes the batch shard `from` sent this replica's shard in tick `tick` from any replica
    /// that holds it, and checks it against the committed `vote` of that shard. `None` if
    /// nobody who answers holds it.
    pub fn fetch_batch(&mut self, from: u32, tick: u64, vote: &Vote) -> Option<Arc<Vec<u8>>> {
        let own = self.shared.own.shard;
        let expected = vote.components.batches[own as usize];
        let held = self.shared.state().batches.get(&(tick, from, own)).cloned();
        // The batches of other shards held here were checked when they came; this replica's
        // own to itself is of its own result, which needn't be the committed one.
        if let Some(held) = held
            && (from != own || Batch::of(&held) == expected)
        {
            return Some(held);
        }
        let total = usize::try_from(expected.bytes).ok()?;
        let url = format!("/replica/batch?tick={tick}&from={from}&to={own}");
        for peer in self.peers_for(from) {
            let Some(bytes) = self.download(&peer, Kind::Batch, &url, total) else {
                continue;
            };
            if Batch::of(&bytes) != expected {
                self.shared.tell(
                    events::Kind::Warning,
                    &format!(
                        "replica {peer} gave a batch of tick {tick} that isn't the committed one: \
                     left out"
                    ),
                );
                continue;
            }
            let batch = Arc::new(bytes);
            let mut state = self.shared.state();
            state.batches.insert((tick, from, own), Arc::clone(&batch));
            return Some(batch);
        }
        None
    }

    /// The replicas of this replica's group that hold the result of a committed tick, `from`
    /// or later: who, the tick, and the committed vote for it. Asking makes them keep the next
    /// result.
    pub fn held_results(&mut self, from: u64) -> error::Result<Vec<(String, u64, Vote)>> {
        let shard = self.shared.own.shard;
        let mut found: Vec<(String, u64, Vote)> = Vec::new();
        for peer in self.peers_for(shard) {
            if self.shared.manifest().replica_named(&peer).map(|r| r.shard) != Some(shard) {
                continue;
            }
            let Some(answer) = self.ask(&peer, Kind::State, "/replica/snapshot") else {
                continue;
            };
            let held: Option<u64> = serde_json::from_slice::<Value>(&answer.body)
                .ok()
                .and_then(|value| value["tick"].as_u64());
            let Some(tick) = held.filter(|&tick| tick >= from) else {
                continue;
            };
            if self.committed(shard, tick)?.is_none() {
                self.pull_votes(shard, tick, true);
            }
            if let Some(vote) = self.committed(shard, tick)? {
                found.push((peer, tick, vote));
            }
        }
        Ok(found)
    }

    /// The digest words of `peer`'s result of tick `tick`, when they are those the committed
    /// `vote` names: then they say, block by block, what the result is.
    pub(super) fn fetch_words(&mut self, peer: &str, tick: u64, vote: &Vote) -> Option<Vec<u32>> {
        let family = digest::block_count(self.shared.shape.nodes) as usize * digest::BLOCK_WORDS;
        let length = digest::FAMILIES * family * size_of::<u32>();
        let url = format!("/replica/words?tick={tick}");
        let theirs = self.download(peer, Kind::State, &url, length)?;
        let theirs: Vec<u32> = bytemuck::pod_collect_to_vec(&theirs);
        let voted = &vote.components;
        let hashes = [voted.nodes, voted.inboxes, voted.edges];
        for (words, hash) in theirs.chunks_exact(family.max(1)).zip(hashes) {
            if words::words_hash(words) != hash {
                return None;
            }
        }
        Some(theirs)
    }
}
