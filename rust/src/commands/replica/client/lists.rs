//! The lists of a result taken from another replica: the length a peer names judged before
//! anything is downloaded.

use crate::commands::replica::client::asking::Client;
use crate::commands::replica::words;
use crate::domain::digest;
use crate::domain::synapse_target::{self, SynapseTargets};
use crate::domain::traffic::Kind;
use crate::domain::vote::Vote;
use crate::engine::barrier;
use crate::platform::hash;

/// The lists of a result taken from another replica.
pub(super) struct TakenLists {
    /// The lists as the tick started, `None` when they are those held already.
    pub(super) targets: Option<SynapseTargets>,
    /// Bytes of the section.
    pub(super) length: u64,
    /// Bytes of it that came over the link.
    pub(super) came: u64,
}

/// What the length a peer names for the lists of a result is to a replica of a shard of `nodes`
/// nodes, which takes lists of at most `bound` bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ListsLength {
    /// A length a section can have, within the bound.
    Fits(u64),
    /// Shorter than the heads, or past what memory can index: no section.
    NoSection,
    /// Past the bound: lists this run has no room for, never downloaded.
    PastBound(u64),
}

/// Judges `used`, the free pointer a peer gave for its lists, for a shard of `nodes` nodes that
/// takes lists of at most `bound` bytes (see [`ListsLength`]).
fn lists_length(used: u64, nodes: u64, bound: u64) -> ListsLength {
    if used < synapse_target::heads_bytes(nodes) || usize::try_from(used).is_err() {
        ListsLength::NoSection
    } else if used > bound {
        ListsLength::PastBound(used)
    } else {
        ListsLength::Fits(used)
    }
}

/// The error of a run that couldn't take the committed lists of tick `tick`: a replica named
/// `used` bytes for them, past the `bound` this run takes ([`Client::lists_bound`]).
pub(super) fn lists_past_bound(tick: u64, used: u64, bound: u64) -> String {
    format!(
        "{} (a replica named {used} bytes for them, past the {bound} this run takes; spikke sync \
         takes them into the file)",
        barrier::outgrown(tick, &barrier::Outgrown::Section)
    )
}

impl Client<'_> {
    /// The length of the lists of `peer`'s result of tick `tick`: its free pointer, the first 8
    /// bytes of the section, when it is one a section can have.
    fn fetch_lists_length(&mut self, peer: &str, tick: u64) -> Option<u64> {
        let nodes = self.shared.shape.nodes;
        let url = format!("/replica/state?tick={tick}&section=targets");
        let head = self.download(
            peer,
            Kind::State,
            &url,
            synapse_target::HEADS_START as usize,
        )?;
        let used = u64::from_le_bytes(head.try_into().ok()?);
        // A section is as long as its lists make it: the GPU holds only a chunk's view of them.
        // What comes is held as it comes, and no longer than the run has room for.
        match lists_length(used, nodes, self.lists_bound) {
            ListsLength::Fits(used) => Some(used),
            ListsLength::NoSection => None,
            ListsLength::PastBound(used) => {
                self.past_bound = Some((tick, used));
                None
            }
        }
    }

    /// The lists of `peer`'s result of tick `tick` (its whole `synapseTarget` section of `used`
    /// bytes, as [`Client::fetch_lists_length`] gave it, within [`Client::lists_bound`]), when they
    /// are those the committed `vote` names, and the bytes that came. What comes is checked whole as a section, sources in the
    /// space too (`SynapseTargets::from_bytes`), and against the vote.
    fn fetch_targets(
        &mut self,
        peer: &str,
        tick: u64,
        vote: &Vote,
        used: u64,
    ) -> Option<(SynapseTargets, u64)> {
        let shape = self.shared.shape;
        let url = format!("/replica/state?tick={tick}&section=targets");
        let bytes = self.download(peer, Kind::State, &url, usize::try_from(used).ok()?)?;
        let targets = SynapseTargets::from_bytes(shape, bytes).ok()?;
        let words = digest::target_words(&targets, shape.first_node);
        (words::words_hash(&words) == vote.components.targets).then_some((targets, used))
    }

    /// The lists of tick `tick`'s committed result, `vote`, from `peer`, unless `held` (the hash
    /// and the length of the lists held here, if any) says they are those already: their hash is
    /// the one the vote names, and their length the one `peer`'s lists have (its free pointer,
    /// which comes first). No lists come then. The length counts too: the same lists with other
    /// holes would compact at another tick than the group's (`SynapseTargets::apply_barrier`), so
    /// those are taken whole. `None` if `peer` doesn't give them.
    pub(super) fn fetch_lists(
        &mut self,
        peer: &str,
        tick: u64,
        vote: &Vote,
        held: Option<(hash::Hash, u64)>,
    ) -> Option<TakenLists> {
        let used = self.fetch_lists_length(peer, tick)?;
        let came = synapse_target::HEADS_START;
        if let Some((hash, length)) = held
            && hash == vote.components.targets
            && length == used
        {
            return Some(TakenLists {
                targets: None,
                length,
                came,
            });
        }
        let (targets, bytes) = self.fetch_targets(peer, tick, vote, used)?;
        Some(TakenLists {
            length: targets.used_bytes(),
            targets: Some(targets),
            came: came + bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The length a peer names for its lists is judged before anything else comes: a section
    /// has its heads, and lists past what the run has room for are never downloaded.
    #[test]
    fn a_peers_length_of_the_lists_is_bounded() {
        let heads = synapse_target::heads_bytes(333);
        assert_eq!(heads, 2672);
        let bound = 10_000;
        assert_eq!(lists_length(heads - 1, 333, bound), ListsLength::NoSection);
        assert_eq!(lists_length(heads, 333, bound), ListsLength::Fits(heads));
        assert_eq!(lists_length(bound, 333, bound), ListsLength::Fits(bound));
        assert_eq!(
            lists_length(bound + 1, 333, bound),
            ListsLength::PastBound(bound + 1)
        );
        assert_eq!(
            lists_length(u64::MAX, 333, u64::MAX - 1),
            ListsLength::PastBound(u64::MAX)
        );
        let message = lists_past_bound(7, 20_000, bound);
        assert!(
            message.starts_with(
                "the incoming lists (synapseTarget) grew past the room this run planned for them \
                 at tick 7: run again to go on"
            ),
            "{message}"
        );
        assert!(
            message.ends_with(
                "(a replica named 20000 bytes for them, past the 10000 this run takes; spikke \
                 sync takes them into the file)"
            ),
            "{message}"
        );
    }
}
