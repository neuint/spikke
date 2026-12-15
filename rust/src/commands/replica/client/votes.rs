//! Votes: pushed to every other replica, asked for when they didn't come, and the committed
//! vote of a tick.

use std::sync::Arc;
use std::sync::mpsc::Receiver;

use crate::commands::replica::client::asking::Client;
use crate::commands::replica::shared::Shared;
use crate::domain::traffic::Kind;
use crate::domain::vote::Vote;
use crate::platform::error;

impl Client<'_> {
    /// Asks the replicas of `shard` for the votes they hold for its tick `tick`; with `relays`,
    /// every other replica too.
    pub fn pull_votes(&mut self, shard: u32, tick: u64, relays: bool) {
        let url = format!("/replica/votes?shard={shard}&tick={tick}");
        for peer in self.peers_for(shard) {
            let of_shard = self
                .shared
                .manifest()
                .replica_named(&peer)
                .is_some_and(|replica| replica.shard == shard);
            if !of_shard && !relays {
                continue;
            }
            if let Some(answer) = self.ask(&peer, Kind::Vote, &url)
                && answer.status == 200
            {
                self.shared.take_votes(&answer.body);
            }
        }
    }

    /// The committed result of tick `tick` of shard `shard`, as far as the votes held say.
    pub fn committed(&self, shard: u32, tick: u64) -> error::Result<Option<Vote>> {
        let state = self.shared.state();
        match state
            .tally
            .committed(shard, tick, self.shared.rule(shard, tick))
        {
            Ok(vote) => Ok(vote.cloned()),
            Err(evidence) => Err(evidence.describe().into()),
        }
    }
}

/// Sends the votes queued for `peer` until the queue is closed.
pub fn push_votes(peer: &str, queue: &Receiver<Arc<Vec<u8>>>, shared: &Shared) {
    for votes in queue {
        // A replica that can't be reached from here gets the votes when it asks for them,
        // directly or through another replica.
        let sent = shared.direct(peer, "/replica/vote", Some(votes.as_slice()));
        if sent.is_ok() {
            shared.state().traffic.sent(peer, Kind::Vote, votes.len());
        }
    }
}
