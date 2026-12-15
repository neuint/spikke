//! The committed result of a tick taken into RAM: whole, or only the blocks that differ from
//! the state held.

use crate::commands::replica::client::asking::Client;
use crate::commands::replica::client::lists;
use crate::commands::replica::shared::Snapshot;
use crate::commands::replica::words;
use crate::domain::digest;
use crate::domain::events;
use crate::domain::format::{INBOX_VALUE_BYTES, NODE_BYTES};
use crate::domain::synapse_target::SynapseTargets;
use crate::domain::traffic::Kind;
use crate::domain::vote::Vote;
use crate::platform::error;
use crate::platform::hash;
use crate::platform::progress;
use crate::platform::size;

/// A state this replica holds when it takes a result: its own result of a tick, which wasn't
/// the committed one, or was overtaken.
pub struct Base {
    pub words: Vec<u32>,
    pub nodes: Vec<u8>,
    pub inboxes: Vec<u8>,
    pub edges: Vec<u8>,
}

impl Client<'_> {
    /// What a search for a committed result that took none ends with: `None`, to ask again
    /// later, unless a replica named lists for it past [`Client::lists_bound`] and none gave
    /// them within it: then the run ends, as lists that outgrow their room end it.
    pub(super) fn no_result_taken<T>(&mut self) -> error::Result<Option<T>> {
        match self.past_bound.take() {
            Some((tick, used)) => Err(lists::lists_past_bound(tick, used, self.lists_bound).into()),
            None => Ok(None),
        }
    }

    /// Takes the result of a tick of this replica's shard, `from` or later, from a replica of
    /// its group that holds one, and checks it against the committed votes: the tick, the node
    /// and edge records after it and what the shard's own edges sent in it. `None` if no
    /// replica that answers holds a committed result yet; asking makes them keep the next one.
    /// `base` is a state held here, if any: it is used up by the first replica that is asked
    /// for blocks. The lists come whole unless `lists`, the hash and length of those held here,
    /// says they are the committed ones (see [`Client::fetch_lists`]).
    pub fn fetch_result(
        &mut self,
        from: u64,
        base: &mut Option<Base>,
        lists: Option<(hash::Hash, u64)>,
    ) -> error::Result<Option<(Snapshot, Option<SynapseTargets>)>> {
        let shape = self.shared.shape;
        for (peer, tick, vote) in self.held_results(from)? {
            // First the blocks that differ from a state held here, if there is one; the whole
            // result if that doesn't give the committed one.
            let mut taken: Option<(Snapshot, u64)> = None;
            if let Some(own) = base.take() {
                taken = self.fetch_blocks(&peer, tick, &vote, own);
            }
            if taken.is_none() {
                taken = self.fetch_whole(&peer, tick, &vote);
            }
            let taken = taken.and_then(|(snapshot, bytes)| {
                let lists = self.fetch_lists(&peer, tick, &vote, lists)?;
                Some((snapshot, bytes, lists))
            });
            let Some((snapshot, bytes, lists)) = taken else {
                self.shared.tell(
                    events::Kind::Warning,
                    &format!(
                        "replica {peer} gave no result of tick {tick}, or one that isn't the \
                     committed one: left out"
                    ),
                );
                continue;
            };
            let whole = words::result_bytes(shape) + lists.length;
            let bytes = bytes + lists.came;
            let mut state = self.shared.state();
            state.taken += 1;
            state.taken_whole += whole;
            state.taken_bytes += bytes;
            let text = format!(
                "took the result of tick {tick} from replica {peer}: {} of its {} over the link",
                progress::human_bytes(bytes),
                progress::human_bytes(whole)
            );
            let at = state.completed;
            state.events.add(events::Kind::Warning, at, text);
            self.past_bound = None;
            return Ok(Some((snapshot, lists.targets)));
        }
        self.no_result_taken()
    }

    /// The whole result of tick `tick` from `peer` but its lists, checked against the committed
    /// `vote`, and the bytes that came.
    fn fetch_whole(&mut self, peer: &str, tick: u64, vote: &Vote) -> Option<(Snapshot, u64)> {
        let shape = self.shared.shape;
        let url = format!("/replica/state?tick={tick}&section=");
        let nodes_len = size::to_usize(shape.node_section_bytes());
        let inbox_len = size::to_usize(shape.inbox_section_bytes());
        let nodes = self.download(peer, Kind::State, &format!("{url}nodes"), nodes_len)?;
        let inboxes = self.download(peer, Kind::State, &format!("{url}inboxes"), inbox_len)?;
        let edges_len = size::to_usize(shape.edge_section_bytes());
        let edges = self.download(peer, Kind::State, &format!("{url}edges"), edges_len)?;
        let words = words::verified_words(shape, vote, &nodes, &inboxes, &edges)?;
        let bytes = nodes.len() + inboxes.len() + edges.len();
        let snapshot = Snapshot {
            tick,
            nodes,
            inboxes,
            edges,
            targets: Vec::new(),
            words,
            kept: None,
        };
        Some((snapshot, bytes as u64))
    }

    /// The result of tick `tick` made of `own`, a state held here, and the blocks of it that
    /// `peer`'s digest words say differ; checked whole against the committed `vote`. With it,
    /// the bytes that came. `None` if that doesn't give the committed result. Not the lists:
    /// they come whole, if at all (see [`Client::fetch_lists`]).
    fn fetch_blocks(
        &mut self,
        peer: &str,
        tick: u64,
        vote: &Vote,
        mut own: Base,
    ) -> Option<(Snapshot, u64)> {
        let shape = self.shared.shape;
        let family = digest::block_count(shape.nodes) as usize * digest::BLOCK_WORDS;
        if own.words.len() != digest::FAMILIES * family {
            return None;
        }
        // The words are the peer's word: only those the committed vote names are compared.
        let theirs = self.fetch_words(peer, tick, vote)?;
        let mut bytes = (theirs.len() * size_of::<u32>()) as u64;
        let per_edge_node = shape.edges_per_node * shape.edge_bytes();
        let per_inbox = u64::from(shape.channels) * INBOX_VALUE_BYTES;
        let sections = [
            ("nodes", NODE_BYTES, &mut own.nodes),
            ("inboxes", per_inbox, &mut own.inboxes),
            ("edges", per_edge_node, &mut own.edges),
        ];
        for (index, (name, per_node, held)) in sections.into_iter().enumerate() {
            let words = index * family..(index + 1) * family;
            let url = format!("/replica/state?tick={tick}&section={name}");
            for blocks in words::differing_blocks(&own.words[words.clone()], &theirs[words.clone()])
            {
                let first = blocks.start * digest::BLOCK_NODES;
                let end = (blocks.end * digest::BLOCK_NODES).min(shape.nodes);
                let range = size::to_usize_range(&(first * per_node..end * per_node));
                let piece =
                    self.download_from(peer, Kind::State, &url, range.start, range.len())?;
                bytes += piece.len() as u64;
                held.get_mut(range)?.copy_from_slice(&piece);
            }
        }
        let words = words::verified_words(shape, vote, &own.nodes, &own.inboxes, &own.edges)?;
        let snapshot = Snapshot {
            tick,
            nodes: own.nodes,
            inboxes: own.inboxes,
            edges: own.edges,
            targets: Vec::new(),
            words,
            kept: None,
        };
        Some((snapshot, bytes))
    }

    /// Tells every other replica to stop the run, with the reason.
    pub fn abort_all(&mut self, reason: &str) {
        for peer in self.peers_for(self.shared.own.shard) {
            self.send(&peer, Kind::Control, "/replica/abort", reason.as_bytes());
        }
    }
}
