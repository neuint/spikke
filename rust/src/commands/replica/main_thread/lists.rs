//! The lists a replica holds: their hash for the vote, and those of a result it took.

use crate::commands::replica::main_thread::replica_run::ReplicaRun;
use crate::commands::replica::words;
use crate::domain::digest;
use crate::domain::synapse_target::{self, SynapseTargets};
use crate::engine::barrier;
use crate::platform::error;
use crate::platform::hash;
use crate::platform::size;

impl ReplicaRun<'_> {
    /// The hash of the digest words of the lists as they are (`digest::target_words`): what a
    /// vote says of them. Computed once for as long as they don't change.
    pub(super) fn lists_hash(&mut self) -> hash::Hash {
        let first_node = self.shared().shape.first_node;
        let targets = &self.targets;
        *self
            .targets_hash
            .get_or_insert_with(|| words::words_hash(&digest::target_words(targets, first_node)))
    }

    /// The hash and the length of the lists held here, for a result to take: lists that are
    /// the committed ones, and as long as the lists of the replica that gives the result, needn't
    /// come (see [`Client::fetch_lists`]).
    pub(super) fn held_lists(&mut self) -> (hash::Hash, u64) {
        (self.lists_hash(), self.targets.used_bytes())
    }

    /// The test hook [`TARGET_FAULT_AT_TICK`]: flips bit 0 of coordinate 0 of the source of the
    /// first entry of a list, the first such source that stays in the space, in RAM and on the
    /// GPU.
    pub(super) fn fault_lists(&mut self) -> error::Result<()> {
        let shape = self.shared().shape;
        let size = shape.dimensions.sizes()[0];
        let mut bytes = self.targets.as_bytes().to_vec();
        for record in 0..shape.nodes {
            let head = size::to_usize(synapse_target::HEADS_START + 8 * record);
            let entry = u64::from_le_bytes(bytes[head..head + 8].try_into().expect("8 bytes"));
            let at = size::to_usize(entry);
            if entry == 0 {
                continue;
            }
            let coordinate = u16::from_le_bytes([bytes[at], bytes[at + 1]]) ^ 1;
            if u32::from(coordinate) >= size {
                continue;
            }
            bytes[at..at + 2].copy_from_slice(&coordinate.to_le_bytes());
            let mut targets = SynapseTargets::from_bytes(shape, bytes)?;
            targets.mark_changed();
            barrier::upload_lists(&mut self.processor, &targets)?;
            self.targets = targets;
            self.targets_hash = None;
            return Ok(());
        }
        Ok(())
    }

    /// Puts `taken`, the lists of a result taken from another replica, in place of this
    /// replica's, if they aren't these already: in RAM, and on the GPU when they are within the
    /// room this run planned for them (`barrier::outgrown_lists`). Past it no tick may read them,
    /// and the run ends after the barrier ([`ReplicaRun::outgrown`]).
    pub(super) fn take_lists(&mut self, taken: Option<SynapseTargets>) -> error::Result<()> {
        let Some(mut targets) = taken else {
            return Ok(());
        };
        // The file doesn't hold them.
        targets.mark_changed();
        match barrier::outgrown_lists(&self.processor, &targets, self.section_cap) {
            None => barrier::upload_lists(&mut self.processor, &targets)?,
            Some(why) => {
                self.outgrown.get_or_insert(why);
            }
        }
        self.targets = targets;
        self.targets_hash = None;
        Ok(())
    }
}
