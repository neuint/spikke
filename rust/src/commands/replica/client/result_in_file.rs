//! The committed result of a tick taken into the file (`file` tier and `sync`).

use std::iter;
use std::ops::Range;

use crate::commands::replica::client::asking::Client;
use crate::commands::replica::server::PIECE_BYTES;
use crate::commands::replica::words;
use crate::domain::digest;
use crate::domain::events;
use crate::domain::format::{INBOX_VALUE_BYTES, NODE_BYTES};
use crate::domain::synapse_target::SynapseTargets;
use crate::domain::traffic::Kind;
use crate::engine::graph_file::{GraphFile, Section};
use crate::platform::error;
use crate::platform::hash;
use crate::platform::progress;
use crate::platform::size;

/// A result a replica in the `file` tier took: the records are in its file.
pub struct TakenInFile {
    pub tick: u64,
    /// What the shard's own edges sent in the tick.
    pub inboxes: Vec<u8>,
    pub words: Vec<u32>,
    /// The lists as the tick started, `None` when they are those held already.
    pub targets: Option<SynapseTargets>,
}

impl Client<'_> {
    /// [`Client::fetch_result`] for a replica in the `file` tier, whose records are in `file`
    /// and nowhere else: what comes is written to the file, and the file is then read back
    /// and compared with the digest words the committed votes name. `own` is the digest words
    /// and the next inboxes of a result the file holds whole, if it does: then only the blocks
    /// that differ come. Returns the tick, what the shard's own edges sent in it, and the
    /// digest words, and the lists (see [`Client::fetch_lists`]; `lists` is the hash and length
    /// of those held here, if any). The file must be marked "being written".
    pub fn fetch_result_in_file(
        &mut self,
        from: u64,
        file: &mut GraphFile,
        own: &mut Option<(Vec<u32>, Vec<u8>)>,
        lists: Option<(hash::Hash, u64)>,
    ) -> error::Result<Option<TakenInFile>> {
        let shape = self.shared.shape;
        for (peer, tick, vote) in self.held_results(from)? {
            let Some(theirs) = self.fetch_words(&peer, tick, &vote) else {
                continue;
            };
            let family = theirs.len() / digest::FAMILIES;
            let blocks = digest::block_count(shape.nodes);
            let (held, mut inboxes) = match own.take() {
                Some((words, inboxes)) if words.len() == theirs.len() => (Some(words), inboxes),
                _ => (None, vec![0u8; size::to_usize(shape.inbox_section_bytes())]),
            };
            // The runs of blocks to take of family `index`: those that differ, or all.
            let wanted = |index: usize| -> Vec<Range<u64>> {
                let words = index * family..(index + 1) * family;
                match &held {
                    Some(held) => words::differing_blocks(&held[words.clone()], &theirs[words]),
                    None => iter::once(0..blocks).collect(),
                }
            };
            let mut bytes = (theirs.len() * size_of::<u32>()) as u64;
            let whole = words::result_bytes(shape);
            let per_edge_node = shape.edges_per_node * shape.edge_bytes();
            let per_inbox = u64::from(shape.channels) * INBOX_VALUE_BYTES;
            let sections = [
                (0, Section::Nodes, "nodes", NODE_BYTES),
                (2, Section::Edges, "edges", per_edge_node),
            ];
            let mut complete = true;
            'sections: for (index, section, name, per_node) in sections {
                let url = format!("/replica/state?tick={tick}&section={name}");
                for run in wanted(index) {
                    let end = (run.end * digest::BLOCK_NODES).min(shape.nodes) * per_node;
                    let mut at = run.start * digest::BLOCK_NODES * per_node;
                    while at < end {
                        let length = size::to_usize(end - at).min(PIECE_BYTES);
                        let piece = self.download_from(
                            &peer,
                            Kind::State,
                            &url,
                            size::to_usize(at),
                            length,
                        );
                        let Some(piece) = piece else {
                            complete = false;
                            break 'sections;
                        };
                        file.write_at(section, at, &piece)?;
                        at += piece.len() as u64;
                        bytes += piece.len() as u64;
                    }
                }
            }
            if complete {
                let url = format!("/replica/state?tick={tick}&section=inboxes");
                for run in wanted(1) {
                    let first = run.start * digest::BLOCK_NODES * per_inbox;
                    let end = (run.end * digest::BLOCK_NODES).min(shape.nodes) * per_inbox;
                    let range = size::to_usize_range(&(first..end));
                    let piece =
                        self.download_from(&peer, Kind::State, &url, range.start, range.len());
                    match (piece, inboxes.get_mut(range)) {
                        (Some(piece), Some(held)) => {
                            bytes += piece.len() as u64;
                            held.copy_from_slice(&piece);
                        }
                        _ => complete = false,
                    }
                }
            }
            // The file was changed: whatever it held whole, it holds no more until what is in
            // it now is found to be the committed result.
            let taken = if complete && words::words_in_file(file, shape, &inboxes)? == theirs {
                self.fetch_lists(&peer, tick, &vote, lists)
            } else {
                None
            };
            if let Some(taken) = taken {
                bytes += taken.came;
                let whole = whole + taken.length;
                let mut state = self.shared.state();
                state.taken += 1;
                state.taken_whole += whole;
                state.taken_bytes += bytes;
                let text = format!(
                    "took the result of tick {tick} from replica {peer}: {} of its {} over the \
                     link",
                    progress::human_bytes(bytes),
                    progress::human_bytes(whole)
                );
                let at = state.completed;
                state.events.add(events::Kind::Warning, at, text);
                drop(state);
                self.past_bound = None;
                return Ok(Some(TakenInFile {
                    tick,
                    inboxes,
                    words: theirs,
                    targets: taken.targets,
                }));
            }
            self.shared.tell(
                events::Kind::Warning,
                &format!(
                    "replica {peer} gave no result of tick {tick}, or one that isn't the committed \
                 one: left out"
                ),
            );
        }
        self.no_result_taken()
    }
}
