//! A vote: a replica's signed word on the result of one tick of its shard, and its bytes on
//! the link.

use crate::domain::vote::components::{Batch, Components};
use crate::platform::error;
use crate::platform::hash::{HASH_BYTES, Hash};
use crate::platform::identity::{Identity, PUBLIC_KEY_BYTES, PublicKey, SIGNATURE_BYTES};

/// What a vote's signature starts with, so a signature made for anything else is never a vote.
const VOTE_LABEL: &[u8] = b"spikke vote 1";

/// "I, `replica`, finished tick `tick` of shard `shard` and got `digest`", signed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vote {
    /// The shard the result is of.
    pub shard: u32,
    /// The tick the result is of, counted from 0.
    pub tick: u64,
    /// Which computation of the tick the result is of: 0, or more when the replicas of the
    /// shard computed the tick again because no quorum agreed (see [`Tally`]).
    pub attempt: u32,
    /// The key of the replica that votes.
    pub replica: PublicKey,
    /// The digest of the result; that of `components`.
    pub digest: Hash,
    /// The result, part by part.
    pub components: Components,
    signature: [u8; SIGNATURE_BYTES],
}

/// Reads fixed-size pieces off the front of a slice.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }
}

impl Vote {
    fn signed_bytes(network: u64, shard: u32, tick: u64, attempt: u32, digest: &Hash) -> Vec<u8> {
        let mut bytes = VOTE_LABEL.to_vec();
        bytes.extend_from_slice(&network.to_le_bytes());
        bytes.extend_from_slice(&shard.to_le_bytes());
        bytes.extend_from_slice(&tick.to_le_bytes());
        bytes.extend_from_slice(&attempt.to_le_bytes());
        bytes.extend_from_slice(digest);
        bytes
    }

    /// The vote of `identity` for the result `components` of computation `attempt` of tick
    /// `tick` of shard `shard`.
    pub fn sign(
        identity: &Identity,
        network: u64,
        shard: u32,
        tick: u64,
        attempt: u32,
        components: Components,
    ) -> error::Result<Vote> {
        let digest = components.digest(network, shard, tick);
        let signed = Vote::signed_bytes(network, shard, tick, attempt, &digest);
        let signature = identity.sign(&signed)?;
        Ok(Vote {
            shard,
            tick,
            attempt,
            replica: identity.public_key(),
            digest,
            components,
            signature,
        })
    }

    /// Whether the vote is what its replica signed for `network`, and its digest that of its
    /// components. Whether the replica may vote for the shard is the manifest's to say.
    #[must_use]
    pub fn is_genuine(&self, network: u64) -> bool {
        self.digest == self.components.digest(network, self.shard, self.tick)
            && self.replica.verifies(
                &Vote::signed_bytes(network, self.shard, self.tick, self.attempt, &self.digest),
                &self.signature,
            )
    }

    /// The vote as bytes, for the link.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(&self.shard.to_le_bytes());
        out.extend_from_slice(&self.tick.to_le_bytes());
        out.extend_from_slice(&self.attempt.to_le_bytes());
        out.extend_from_slice(self.replica.as_bytes());
        out.extend_from_slice(&self.digest);
        self.components.encode(&mut out);
        out.extend_from_slice(&self.signature);
        out
    }

    /// Reads one vote off the front of `bytes`: the vote and what follows it. `None` if the
    /// bytes aren't a vote; a decoded vote still has to be checked with [`Vote::is_genuine`].
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<(Vote, &[u8])> {
        let mut reader = Reader(bytes);
        let shard = u32::from_le_bytes(reader.take()?);
        let tick = u64::from_le_bytes(reader.take()?);
        let attempt = u32::from_le_bytes(reader.take()?);
        let replica = PublicKey::from_bytes(reader.take::<PUBLIC_KEY_BYTES>()?);
        let digest: Hash = reader.take::<HASH_BYTES>()?;
        let count = u32::from_le_bytes(reader.take()?);
        // A shard count is small; a huge one is not a vote and must not reserve memory.
        if count > 1 << 16 {
            return None;
        }
        let mut batches: Vec<Batch> = Vec::with_capacity(count as usize);
        for _ in 0..count {
            batches.push(Batch {
                hash: reader.take::<HASH_BYTES>()?,
                bytes: u64::from_le_bytes(reader.take()?),
            });
        }
        let components = Components {
            batches,
            nodes: reader.take::<HASH_BYTES>()?,
            inboxes: reader.take::<HASH_BYTES>()?,
            edges: reader.take::<HASH_BYTES>()?,
            targets: reader.take::<HASH_BYTES>()?,
        };
        let signature = reader.take::<SIGNATURE_BYTES>()?;
        let vote = Vote {
            shard,
            tick,
            attempt,
            replica,
            digest,
            components,
            signature,
        };
        Some((vote, reader.0))
    }

    /// Every vote in `bytes`, which holds nothing else; `None` if it does.
    #[must_use]
    pub fn decode_all(mut bytes: &[u8]) -> Option<Vec<Vote>> {
        let mut votes: Vec<Vote> = Vec::new();
        while !bytes.is_empty() {
            let (vote, rest) = Vote::decode(bytes)?;
            votes.push(vote);
            bytes = rest;
        }
        Some(votes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::vote::testing;

    #[test]
    fn a_vote_survives_the_link_and_is_bound_to_everything_it_says() {
        let (_dir, keys) = testing::identities(2);
        let first = testing::vote(&keys[0], 5, 1);
        let mut bytes = first.encode();
        bytes.extend(testing::vote(&keys[1], 5, 1).encode());
        let decoded = Vote::decode_all(&bytes).expect("two votes");
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0], first);
        assert!(decoded.iter().all(|vote| vote.is_genuine(7)));
        assert_eq!(first.components.batches[1].bytes, 24);

        // Another network, tick, shard, result or signer: not this vote.
        assert!(!first.is_genuine(8));
        let mut other = first.clone();
        other.tick = 6;
        assert!(!other.is_genuine(7));
        let mut other = first.clone();
        other.attempt = 1;
        assert!(!other.is_genuine(7));
        let mut other = first.clone();
        other.shard = 1;
        assert!(!other.is_genuine(7));
        let mut other = first.clone();
        other.components.nodes[0] ^= 1;
        assert!(!other.is_genuine(7));
        let mut other = first.clone();
        other.replica = keys[1].public_key();
        assert!(!other.is_genuine(7));

        assert!(Vote::decode_all(&bytes[..bytes.len() - 1]).is_none());
        assert!(Vote::decode(&[0xFF; 60]).is_none());
        assert_eq!(Vote::decode_all(&[]), Some(Vec::new()));
    }

    #[test]
    fn the_digest_covers_targets() {
        let (_dir, keys) = testing::identities(1);
        let first = testing::vote(&keys[0], 5, 1);
        let decoded = Vote::decode_all(&first.encode()).expect("one vote");
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0], first);
        assert_eq!(decoded[0].components.targets, [4; HASH_BYTES]);
        let mut other = first.components.clone();
        other.targets[0] ^= 1;
        assert_ne!(other.digest(7, 0, 5), first.digest, "other lists");
        let mut forged = first.clone();
        forged.components.targets[0] ^= 1;
        assert!(!forged.is_genuine(7));
        // Encoded after the edges, just before the signature.
        let bytes = first.encode();
        let at = bytes.len() - SIGNATURE_BYTES - HASH_BYTES;
        assert_eq!(bytes[at..at + HASH_BYTES], [4; HASH_BYTES]);
        assert_eq!(bytes[at - HASH_BYTES..at], [3; HASH_BYTES]);
    }
}
