//! What a vote is cast on: the digest of a tick's result, made of its parts.

use crate::platform::hash::{self, Hash};

/// What a result's digest starts with.
const RESULT_LABEL: &[u8] = b"spikke result 3";

/// What one shard sent another in one tick (the signals, the edits of the other's edges, the
/// changes of destination of every shard's lists and the edges to add that lead into the
/// other), by what names it: the hash of its bytes, and their number. The layout of a batch
/// is `commands/replica`'s (`batches_of`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Batch {
    /// SHA-256 of the bytes.
    pub hash: Hash,
    /// Number of bytes.
    pub bytes: u64,
}

impl Batch {
    /// Names `bytes`, the bytes of a batch.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Batch {
        Batch {
            hash: hash::sha256(&[bytes]),
            bytes: bytes.len() as u64,
        }
    }
}

/// What a replica computed in one tick, part by part, so that whoever takes a part from someone
/// else can check it alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Components {
    /// The batch to each shard of the network, in shard order. The one to the replica's own
    /// shard holds the edits of its own edges, which are applied at the barrier with those
    /// the other shards ask for.
    pub batches: Vec<Batch>,
    /// SHA-256 of the digest words of the node records after the tick.
    pub nodes: Hash,
    /// SHA-256 of the digest words of what the shard's own edges sent in the tick.
    pub inboxes: Hash,
    /// SHA-256 of the digest words of the edge records after the tick, as the edges' own
    /// results left them: before the barrier, which applies the edits the batches carry.
    pub edges: Hash,
    /// SHA-256 of the digest words of the shard's lists (`digest::target_words`) as they were
    /// when the tick started: no tick changes them, the barrier does.
    pub targets: Hash,
}

impl Components {
    pub(super) fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&(self.batches.len() as u32).to_le_bytes());
        for batch in &self.batches {
            out.extend_from_slice(&batch.hash);
            out.extend_from_slice(&batch.bytes.to_le_bytes());
        }
        out.extend_from_slice(&self.nodes);
        out.extend_from_slice(&self.inboxes);
        out.extend_from_slice(&self.edges);
        out.extend_from_slice(&self.targets);
    }

    /// The digest that names this result of tick `tick` of shard `shard` of `network`.
    #[must_use]
    pub fn digest(&self, network: u64, shard: u32, tick: u64) -> Hash {
        let mut bytes: Vec<u8> = Vec::new();
        self.encode(&mut bytes);
        hash::sha256(&[
            RESULT_LABEL,
            &network.to_le_bytes(),
            &shard.to_le_bytes(),
            &tick.to_le_bytes(),
            &bytes,
        ])
    }
}
