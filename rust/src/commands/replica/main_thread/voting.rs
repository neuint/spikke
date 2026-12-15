//! The vote for a tick this replica computed: its batches to every shard, the digest of the
//! result signed, and the vote cast.

use std::sync::Arc;

use crate::commands::replica::batch;
use crate::commands::replica::main_thread::replica_run::ReplicaRun;
use crate::commands::replica::words;
use crate::domain::digest;
use crate::domain::edit;
use crate::domain::vote::{Batch, Components, Vote};
use crate::engine::barrier;
use crate::platform::error;
use crate::platform::hash;

impl ReplicaRun<'_> {
    /// Takes what the tick just computed left for the barrier, and makes the batch of it to
    /// every shard: the signals, the edits of that shard's synapses, every change of
    /// destination, and the synapses to add that lead into it. Returns the batches, in shard
    /// order, and the count of signals.
    pub(super) fn batches_of_tick(&mut self) -> error::Result<(Vec<Vec<u8>>, u64)> {
        let shape = self.shared().shape;
        let sent = self.processor.take_sent();
        let moved = self.processor.take_destinations();
        let connects = self.processor.take_connects();
        // An edit of a synapse that doesn't exist is dropped before the batches, and counted.
        let mut edits = self.processor.take_edits();
        let asked = edits.len();
        edits.retain(|edit| edit::is_valid(edit, shape));
        self.dropped_edits = (asked - edits.len()) as u64;
        // Every shard's lists follow where this tick moved synapses to, its own synapses' results
        // and the destinations its neurons set of any synapse.
        let destinations = barrier::destination_changes(moved, &edits, &self.ranges, shape);
        let edges = shape.edges_per_node;
        let batches =
            batch::batches_of(&sent, edits, &destinations, edges, &connects, &self.ranges)?;
        Ok((batches, sent.len() as u64))
    }

    /// Signs this replica's vote for the result of tick `tick`: the `batches`, the digest
    /// `words` of the node records, of what the shard's own edges sent and of the edge records,
    /// and `lists`, the hash of the lists the tick read.
    pub(super) fn vote_for(
        &self,
        tick: u64,
        lists: hash::Hash,
        batches: &[Vec<u8>],
        words: &[u32],
    ) -> error::Result<Vote> {
        let shape = self.shared().shape;
        let family = words.len() / digest::FAMILIES;
        let mut nodes = words::words_hash(&words[..family]);
        let inboxes = words::words_hash(&words[family..2 * family]);
        let edges = words::words_hash(&words[2 * family..]);
        if self.lie_from.is_some_and(|from| tick >= from) {
            nodes[0] ^= 1;
        }
        let components = Components {
            batches: batches.iter().map(|batch| Batch::of(batch)).collect(),
            nodes,
            inboxes,
            edges,
            targets: lists,
        };
        Vote::sign(
            self.identity,
            shape.network,
            self.shared().own.shard,
            tick,
            self.attempt,
            components,
        )
    }

    /// Casts `vote`, this replica's own: keeps the `batches` of its tick for the shards that
    /// ask, counts the vote, and queues it for every other replica. `signals` is the count of
    /// signals the tick sent.
    pub(super) fn cast(&mut self, vote: Vote, batches: Vec<Vec<u8>>, signals: u64) {
        let (own, tick) = (self.shared().own.shard, vote.tick);
        let encoded = Arc::new(vote.encode());
        let votes = {
            let members = self.shared().members();
            let listed = members.manifest_at(tick).replica_with(&vote.replica);
            listed.is_some_and(|replica| replica.shard == own)
        };
        self.own_digest = Some(vote.digest);
        {
            let mut state = self.shared().state();
            state.signals_out += signals;
            for (to, batch) in (0u32..).zip(batches) {
                state.batches.insert((tick, own, to), Arc::new(batch));
            }
            // A replica that computes a tick from before the manifest that lists it has no
            // vote in that tick: its result is only compared with the committed one.
            if votes {
                self.shared().count(&mut state, vote);
            }
        }
        for (_, sender) in self.senders.iter().filter(|_| votes) {
            // A queue whose thread is gone has nobody to send to any more.
            let _ = sender.send(Arc::clone(&encoded));
        }
    }
}
