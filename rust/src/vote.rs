//! Votes and the commit rule: pure, no I/O.
//!
//! A replica that finished a tick of its shard signs a vote for the digest of its result. A
//! tick of a shard is committed when as many replicas as the shard's quorum voted for the same
//! digest; everyone who holds those votes accepts that result, so there is no coordinator. A
//! vote is as good from a relay as from its author: the signature is in it.

use std::collections::BTreeMap;

use crate::digest::{self, HASH_BYTES, Hash};
use crate::gpu;
use crate::identity::{Identity, PUBLIC_KEY_BYTES, PublicKey, SIGNATURE_BYTES};

/// What a vote's signature starts with, so a signature made for anything else is never a vote.
const VOTE_LABEL: &[u8] = b"spikke vote 1";

/// What a result's digest starts with.
const RESULT_LABEL: &[u8] = b"spikke result 1";

/// The signals one shard sent another in one tick, by what names them: the hash of the sorted
/// and summed records, and how many there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Batch {
    /// SHA-256 of the records.
    pub hash: Hash,
    /// Number of records.
    pub count: u64,
}

impl Batch {
    /// Names `records`, the bytes of a batch.
    #[must_use]
    pub fn of(records: &[u8]) -> Batch {
        Batch {
            hash: digest::sha256(&[records]),
            count: (records.len() / BATCH_RECORD_BYTES) as u64,
        }
    }
}

/// Bytes of one record of a batch: the receiver's index in its file, the channel, the amount.
pub const BATCH_RECORD_BYTES: usize = 12;

/// What a replica computed in one tick, part by part, so that whoever takes a part from someone
/// else can check it alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Components {
    /// The batch to each shard of the network, in shard order; the one to the replica's own
    /// shard is empty.
    pub batches: Vec<Batch>,
    /// SHA-256 of the digest words of the node records after the tick.
    pub nodes: Hash,
    /// SHA-256 of the digest words of what the shard's own edges sent in the tick.
    pub inboxes: Hash,
    /// SHA-256 of the digest words of the edge records after the tick; of zeros for a model
    /// that doesn't learn, whose edges no tick changes.
    pub edges: Hash,
}

impl Components {
    fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&(self.batches.len() as u32).to_le_bytes());
        for batch in &self.batches {
            out.extend_from_slice(&batch.hash);
            out.extend_from_slice(&batch.count.to_le_bytes());
        }
        out.extend_from_slice(&self.nodes);
        out.extend_from_slice(&self.inboxes);
        out.extend_from_slice(&self.edges);
    }

    /// The digest that names this result of tick `tick` of shard `shard` of `network`.
    #[must_use]
    pub fn digest(&self, network: u64, shard: u32, tick: u64) -> Hash {
        let mut bytes: Vec<u8> = Vec::new();
        self.encode(&mut bytes);
        digest::sha256(&[
            RESULT_LABEL,
            &network.to_le_bytes(),
            &shard.to_le_bytes(),
            &tick.to_le_bytes(),
            &bytes,
        ])
    }
}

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
    ) -> gpu::Result<Vote> {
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
                count: u64::from_le_bytes(reader.take()?),
            });
        }
        let components = Components {
            batches,
            nodes: reader.take::<HASH_BYTES>()?,
            inboxes: reader.take::<HASH_BYTES>()?,
            edges: reader.take::<HASH_BYTES>()?,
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

/// Proof that replicas did what an honest one never does. Both sets of votes are signed, so
/// anyone can check it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Evidence {
    /// One replica signed two different results for one computation of a tick.
    TwoVotes(Box<Vote>, Box<Vote>),
    /// Two different results of one tick each have a quorum of votes: as many replicas as a
    /// quorum lied together.
    TwoQuorums(Vec<Vote>, Vec<Vote>),
}

impl Evidence {
    /// What happened, with the votes that prove it as hex.
    #[must_use]
    pub fn describe(&self) -> String {
        let hex = |votes: &[&Vote]| {
            let list: Vec<String> = votes.iter().map(|v| digest::hex(&v.encode())).collect();
            list.join("\n  ")
        };
        match self {
            Evidence::TwoVotes(first, second) => format!(
                "replica {} signed two results for tick {} of shard {}; the votes:\n  {}",
                first.replica,
                first.tick,
                first.shard,
                hex(&[first, second])
            ),
            Evidence::TwoQuorums(first, second) => {
                let all: Vec<&Vote> = first.iter().chain(second).collect();
                format!(
                    "tick {} of shard {} has two different results with a quorum each ({} and \
                     {} votes); the votes:\n  {}",
                    first[0].tick,
                    first[0].shard,
                    first.len(),
                    second.len(),
                    hex(&all)
                )
            }
        }
    }
}

/// How the ticks of one shard are committed: `quorum` equal votes of its `size` replicas, and
/// up to `retries` more computations of a tick whose votes can't give a quorum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    pub quorum: usize,
    pub size: usize,
    pub retries: u32,
}

/// The votes a replica holds, by tick and shard.
///
/// A replica votes once for each computation (attempt) of a tick. Attempt 0 counts first.
/// When its votes can't give a quorum any more (the largest group of equal votes, with every
/// replica that hasn't voted, is smaller), the attempt is dead and the next one counts, up to
/// [`Rule::retries`]: every replica of the shard computes the tick again from the state before
/// it. A dead attempt stays dead and a committed one stays committed whatever votes come
/// later, so everyone who holds the same votes finds the same attempt and the same result.
#[derive(Debug, Default)]
pub struct Tally {
    votes: BTreeMap<(u64, u32), Vec<Vote>>,
}

impl Tally {
    /// Takes in a genuine vote of a replica that may vote for its shard (the caller checked
    /// both). Returns whether it is new; a second, different vote of the same replica for the
    /// same attempt of the same tick is evidence against it.
    pub fn add(&mut self, vote: Vote) -> Result<bool, Evidence> {
        let votes = self.votes.entry((vote.tick, vote.shard)).or_default();
        let same = |held: &&Vote| held.replica == vote.replica && held.attempt == vote.attempt;
        if let Some(held) = votes.iter().find(same) {
            if held.digest == vote.digest {
                return Ok(false);
            }
            return Err(Evidence::TwoVotes(Box::new(held.clone()), Box::new(vote)));
        }
        votes.push(vote);
        Ok(true)
    }

    /// The votes held for tick `tick` of shard `shard`, of every attempt.
    #[must_use]
    pub fn votes(&self, shard: u32, tick: u64) -> &[Vote] {
        self.votes.get(&(tick, shard)).map_or(&[], Vec::as_slice)
    }

    /// The votes for attempt `attempt` of tick `tick` of shard `shard`, grouped by digest,
    /// largest group first and equal sizes by digest.
    fn groups(&self, shard: u32, tick: u64, attempt: u32) -> Vec<Vec<&Vote>> {
        let mut by_digest: BTreeMap<Hash, Vec<&Vote>> = BTreeMap::new();
        for vote in self.votes(shard, tick) {
            if vote.attempt == attempt {
                by_digest.entry(vote.digest).or_default().push(vote);
            }
        }
        let mut groups: Vec<Vec<&Vote>> = by_digest.into_values().collect();
        groups.sort_by_key(|group| usize::MAX - group.len());
        groups
    }

    /// Whether attempt `attempt` can still give a quorum.
    fn is_open(&self, shard: u32, tick: u64, attempt: u32, rule: Rule) -> bool {
        let groups = self.groups(shard, tick, attempt);
        let voted: usize = groups.iter().map(Vec::len).sum();
        let largest = groups.first().map_or(0, Vec::len);
        largest + rule.size.saturating_sub(voted) >= rule.quorum
    }

    /// The attempt of tick `tick` of shard `shard` that counts: the first that isn't dead.
    /// One past [`Rule::retries`] when all of them are.
    #[must_use]
    pub fn attempt(&self, shard: u32, tick: u64, rule: Rule) -> u32 {
        (0..=rule.retries)
            .find(|&attempt| self.is_open(shard, tick, attempt, rule))
            .unwrap_or(rule.retries + 1)
    }

    /// The committed result of tick `tick` of shard `shard`, if a quorum of equal votes is held
    /// for the attempt that counts: one of those votes. Two results with a quorum each are
    /// evidence.
    pub fn committed(&self, shard: u32, tick: u64, rule: Rule) -> Result<Option<&Vote>, Evidence> {
        let groups = self.groups(shard, tick, self.attempt(shard, tick, rule));
        match groups.as_slice() {
            [first, second, ..] if second.len() >= rule.quorum => Err(Evidence::TwoQuorums(
                first.iter().map(|&vote| vote.clone()).collect(),
                second.iter().map(|&vote| vote.clone()).collect(),
            )),
            [first, ..] if first.len() >= rule.quorum => Ok(Some(first[0])),
            _ => Ok(None),
        }
    }

    /// Whether tick `tick` of shard `shard` can still be committed: an attempt is left that
    /// isn't dead.
    #[must_use]
    pub fn can_commit(&self, shard: u32, tick: u64, rule: Rule) -> bool {
        self.attempt(shard, tick, rule) <= rule.retries
    }

    /// The last tick of shard `shard` that is committed by the votes held; `rule` gives the
    /// rule of a tick, which changes when a run goes on with another manifest.
    #[must_use]
    pub fn last_committed(&self, shard: u32, rule: impl Fn(u64) -> Rule) -> Option<u64> {
        self.votes
            .keys()
            .rev()
            .filter(|(_, of)| *of == shard)
            .map(|(tick, _)| *tick)
            .find(|&tick| matches!(self.committed(shard, tick, rule(tick)), Ok(Some(_))))
    }

    /// Forgets the votes of ticks before `tick`.
    pub fn forget_before(&mut self, tick: u64) {
        self.votes = self.votes.split_off(&(tick, 0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identities(count: usize) -> (tempfile::TempDir, Vec<Identity>) {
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
        }
    }

    fn vote(identity: &Identity, tick: u64, seed: u8) -> Vote {
        vote_in(identity, tick, 0, seed)
    }

    fn vote_in(identity: &Identity, tick: u64, attempt: u32, seed: u8) -> Vote {
        Vote::sign(identity, 7, 0, tick, attempt, components(seed)).expect("vote")
    }

    fn rule(quorum: usize, size: usize) -> Rule {
        Rule {
            quorum,
            size,
            retries: 0,
        }
    }

    #[test]
    fn a_vote_survives_the_link_and_is_bound_to_everything_it_says() {
        let (_dir, keys) = identities(2);
        let first = vote(&keys[0], 5, 1);
        let mut bytes = first.encode();
        bytes.extend(vote(&keys[1], 5, 1).encode());
        let decoded = Vote::decode_all(&bytes).expect("two votes");
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0], first);
        assert!(decoded.iter().all(|vote| vote.is_genuine(7)));
        assert_eq!(first.components.batches[1].count, 2);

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
    fn a_tick_commits_with_a_quorum_of_equal_votes() {
        let (_dir, keys) = identities(3);
        let mut tally = Tally::default();
        assert_eq!(tally.committed(0, 5, rule(1, 9)), Ok(None));
        assert_eq!(tally.add(vote(&keys[0], 5, 1)), Ok(true));
        assert_eq!(tally.add(vote(&keys[0], 5, 1)), Ok(false));
        // First wins with a quorum of 1; with 2 the tick waits for a second equal vote.
        assert!(tally.committed(0, 5, rule(1, 9)).unwrap().is_some());
        assert_eq!(tally.committed(0, 5, rule(2, 9)), Ok(None));
        assert_eq!(tally.add(vote(&keys[1], 5, 9)), Ok(true));
        assert_eq!(tally.committed(0, 5, rule(2, 9)), Ok(None));
        assert!(tally.can_commit(0, 5, rule(2, 3)));
        assert!(!tally.can_commit(0, 5, rule(2, 2)));
        assert!(!tally.can_commit(0, 5, rule(3, 3)));
        assert_eq!(tally.add(vote(&keys[2], 5, 1)), Ok(true));
        let committed = tally
            .committed(0, 5, rule(2, 9))
            .unwrap()
            .expect("committed");
        assert_eq!(committed.digest, vote(&keys[0], 5, 1).digest);
        assert_eq!(tally.votes(0, 5).len(), 3);
        assert_eq!(tally.votes(1, 5).len(), 0);
        assert!(tally.can_commit(0, 6, rule(3, 3)));
    }

    #[test]
    fn the_last_committed_tick_and_forgetting() {
        let (_dir, keys) = identities(2);
        let mut tally = Tally::default();
        for tick in 3..6 {
            tally.add(vote(&keys[0], tick, 1)).unwrap();
        }
        tally.add(vote(&keys[1], 4, 1)).unwrap();
        assert_eq!(tally.last_committed(0, |_| rule(1, 9)), Some(5));
        assert_eq!(tally.last_committed(0, |_| rule(2, 9)), Some(4));
        assert_eq!(tally.last_committed(1, |_| rule(1, 9)), None);
        tally.forget_before(5);
        assert_eq!(tally.last_committed(0, |_| rule(2, 9)), None);
        assert_eq!(tally.votes(0, 5).len(), 1);
        assert!(tally.votes(0, 4).is_empty());
    }

    #[test]
    fn two_votes_of_one_replica_are_evidence() {
        let (_dir, keys) = identities(1);
        let mut tally = Tally::default();
        tally.add(vote(&keys[0], 5, 1)).unwrap();
        let evidence = tally.add(vote(&keys[0], 5, 2)).unwrap_err();
        assert!(matches!(&evidence, Evidence::TwoVotes(a, b) if a.digest != b.digest));
        assert!(
            evidence
                .describe()
                .contains("signed two results for tick 5")
        );
        // The first vote stays the replica's vote.
        assert_eq!(tally.votes(0, 5).len(), 1);
    }

    #[test]
    fn two_quorums_for_one_tick_are_evidence() {
        let (_dir, keys) = identities(4);
        let mut tally = Tally::default();
        for (k, key) in keys.iter().enumerate() {
            tally.add(vote(key, 5, 1 + (k as u8 % 2))).unwrap();
        }
        let evidence = tally.committed(0, 5, rule(2, 9)).unwrap_err();
        assert!(matches!(&evidence, Evidence::TwoQuorums(a, b) if a.len() == 2 && b.len() == 2));
        assert!(evidence.describe().contains("two different results"));
        // A quorum of 3 was never reached by either.
        assert_eq!(tally.committed(0, 5, rule(3, 9)), Ok(None));
    }

    #[test]
    fn a_tick_without_a_quorum_is_computed_again() {
        let (_dir, keys) = identities(3);
        let once = rule(2, 3);
        let again = Rule { retries: 1, ..once };
        let mut tally = Tally::default();
        // Two votes that differ leave attempt 0 open while the third replica hasn't voted.
        tally.add(vote(&keys[0], 5, 1)).unwrap();
        tally.add(vote(&keys[1], 5, 2)).unwrap();
        assert_eq!(tally.attempt(0, 5, again), 0);
        // A vote for the next attempt doesn't count before this one is dead.
        tally.add(vote_in(&keys[0], 5, 1, 4)).unwrap();
        assert_eq!(tally.committed(0, 5, again), Ok(None));
        tally.add(vote(&keys[2], 5, 3)).unwrap();
        assert_eq!(tally.attempt(0, 5, again), 1);
        assert!(tally.can_commit(0, 5, again));
        assert!(
            !tally.can_commit(0, 5, once),
            "without retries the tick is lost"
        );
        assert_eq!(tally.committed(0, 5, again), Ok(None));
        // The second vote of a replica is no evidence when it is of another attempt.
        tally.add(vote_in(&keys[1], 5, 1, 4)).unwrap();
        let committed = tally.committed(0, 5, again).unwrap().expect("committed");
        assert_eq!(
            (committed.attempt, committed.digest),
            (1, vote(&keys[0], 5, 4).digest)
        );
        assert_eq!(tally.last_committed(0, |_| again), Some(5));
        // Two different votes for one attempt still are.
        let evidence = tally.add(vote_in(&keys[1], 5, 1, 6)).unwrap_err();
        assert!(matches!(evidence, Evidence::TwoVotes(..)));
        // An attempt that is dead too ends it.
        let mut tally = Tally::default();
        for attempt in 0..2 {
            for (key, seed) in keys.iter().zip(1u8..) {
                tally
                    .add(vote_in(key, 6, attempt, seed + 3 * attempt as u8))
                    .unwrap();
            }
        }
        assert_eq!(tally.attempt(0, 6, again), 2);
        assert!(!tally.can_commit(0, 6, again));
        assert_eq!(tally.committed(0, 6, again), Ok(None));
    }
}
