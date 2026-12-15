//! What the tests of this folder share.

use crate::domain::vote::components::{Batch, Components};
use crate::domain::vote::signed::Vote;
use crate::platform::hash::HASH_BYTES;
use crate::platform::identity::Identity;

pub(super) fn identities(count: usize) -> (tempfile::TempDir, Vec<Identity>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let list = (0..count)
        .map(|k| Identity::create(&dir.path().join(format!("{k}.key"))).expect("a key"))
        .collect();
    (dir, list)
}

fn components(seed: u8) -> Components {
    Components {
        batches: vec![Batch::of(&[]), Batch::of(&[seed; 24])],
        nodes: [seed; HASH_BYTES],
        inboxes: [seed.wrapping_add(1); HASH_BYTES],
        edges: [seed.wrapping_add(2); HASH_BYTES],
        targets: [seed.wrapping_add(3); HASH_BYTES],
    }
}

pub(super) fn vote(identity: &Identity, tick: u64, seed: u8) -> Vote {
    vote_in(identity, tick, 0, seed)
}

pub(super) fn vote_in(identity: &Identity, tick: u64, attempt: u32, seed: u8) -> Vote {
    Vote::sign(identity, 7, 0, tick, attempt, components(seed)).expect("vote")
}
