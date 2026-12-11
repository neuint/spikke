//! What a tick made of one file, as numbers replicas can compare: the digest words the shader
//! sums on the GPU (`digest` in `shaders/bindings.wesl`), computed here on the host from the
//! same bytes, and the SHA-256 that names a result.
//!
//! The words are sums of one hash per neuron, a block of [`BLOCK_NODES`] neurons at a time, so
//! they don't depend on the order the GPU reached the neurons in. They catch faults and tell
//! which block differs; they are not a cryptographic hash, and what must not be forged (the
//! signals to other shards, a whole result) goes through SHA-256.

use aws_lc_rs::digest::{self, SHA256};

use crate::format::{INBOX_VALUE_BYTES, NODE_BYTES};

/// Nodes summed into one block; `DIGEST_BLOCK_SIZE` in `shaders/constants.wesl`.
pub const BLOCK_NODES: u64 = 1024;

/// Words of one block's sum; `DIGEST_WORDS` in `shaders/constants.wesl`.
pub const BLOCK_WORDS: usize = 4;

/// Bytes of a SHA-256.
pub const HASH_BYTES: usize = 32;

/// A SHA-256.
pub type Hash = [u8; HASH_BYTES];

/// What starts the hash of a node record and of a node's inbox; the same in `graph.wesl`.
const NODE_SALT: u32 = 0x6E6F_6465;
const INBOX_SALT: u32 = 0x696E_626F;

/// `mix` of `shaders/api.wesl`.
#[must_use]
pub fn mix(a: u32, b: u32) -> u32 {
    let mut h = a ^ b.wrapping_mul(0x9E37_79B9).wrapping_add(0x7F4A_7C15);
    h ^= h >> 16;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2_AE35);
    h ^ (h >> 16)
}

/// Number of blocks `nodes` nodes fill.
#[must_use]
pub fn block_count(nodes: u64) -> u64 {
    nodes.div_ceil(BLOCK_NODES)
}

/// Bytes of the GPU's digest buffer for a file of `nodes` nodes: the node blocks, then the
/// inbox blocks.
#[must_use]
pub fn buffer_bytes(nodes: u64) -> u64 {
    2 * block_count(nodes) * (BLOCK_WORDS * size_of::<u32>()) as u64
}

fn add(words: &mut [u32], node: usize, h: u32) {
    let block = node / BLOCK_NODES as usize;
    for (j, word) in words[block * BLOCK_WORDS..][..BLOCK_WORDS]
        .iter_mut()
        .enumerate()
    {
        *word = word.wrapping_add(mix(h, j as u32 + 1));
    }
}

fn word_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

/// The digest words of a file's node section: what `tick` sums for the same records.
#[must_use]
pub fn node_words(nodes: &[u8]) -> Vec<u32> {
    let node_bytes = NODE_BYTES as usize;
    let count = nodes.len() / node_bytes;
    let mut words = vec![0u32; block_count(count as u64) as usize * BLOCK_WORDS];
    for (n, record) in nodes.chunks_exact(node_bytes).enumerate() {
        let mut h = mix(mix(NODE_SALT, n as u32), u32::from(record[0]));
        for at in (1..node_bytes).step_by(4) {
            h = mix(h, word_at(record, at));
        }
        add(&mut words, n, h);
    }
    words
}

/// The digest words of a file's inboxes, `channels` values per node: what `seal` sums.
#[must_use]
pub fn inbox_words(inboxes: &[u8], channels: u32) -> Vec<u32> {
    let inbox_bytes = channels as usize * INBOX_VALUE_BYTES as usize;
    let count = inboxes.len() / inbox_bytes;
    let mut words = vec![0u32; block_count(count as u64) as usize * BLOCK_WORDS];
    for (n, inbox) in inboxes.chunks_exact(inbox_bytes).enumerate() {
        let mut h = mix(INBOX_SALT, n as u32);
        for at in (0..inbox_bytes).step_by(4) {
            h = mix(h, word_at(inbox, at));
        }
        add(&mut words, n, h);
    }
    words
}

/// SHA-256 of `parts`, one after the other.
#[must_use]
pub fn sha256(parts: &[&[u8]]) -> Hash {
    let mut context = digest::Context::new(&SHA256);
    for part in parts {
        context.update(part);
    }
    context
        .finish()
        .as_ref()
        .try_into()
        .expect("a SHA-256 is 32 bytes")
}

/// `hash` as hex.
#[must_use]
pub fn hex(hash: &[u8]) -> String {
    let mut text = String::with_capacity(2 * hash.len());
    for byte in hash {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_matches_the_shader_for_known_values() {
        // Worked by hand from the definition; the GPU test compares whole digests.
        assert_eq!(mix(0, 0), {
            let mut h: u32 = 0x7F4A_7C15;
            h ^= h >> 16;
            h = h.wrapping_mul(0x85EB_CA6B);
            h ^= h >> 13;
            h = h.wrapping_mul(0xC2B2_AE35);
            h ^ (h >> 16)
        });
        assert_ne!(mix(1, 2), mix(2, 1));
    }

    #[test]
    fn one_changed_byte_changes_only_its_block() {
        let nodes = vec![7u8; (2 * BLOCK_NODES + 5) as usize * NODE_BYTES as usize];
        let before = node_words(&nodes);
        assert_eq!(before.len(), 3 * BLOCK_WORDS);
        let mut changed = nodes.clone();
        changed[(BLOCK_NODES as usize + 3) * NODE_BYTES as usize + 9] ^= 1;
        let after = node_words(&changed);
        assert_ne!(
            before[BLOCK_WORDS..2 * BLOCK_WORDS],
            after[BLOCK_WORDS..2 * BLOCK_WORDS]
        );
        assert_eq!(before[..BLOCK_WORDS], after[..BLOCK_WORDS]);
        assert_eq!(before[2 * BLOCK_WORDS..], after[2 * BLOCK_WORDS..]);
    }

    #[test]
    fn equal_records_at_different_places_hash_differently() {
        // Two nodes swapped give other sums: the index is part of each hash.
        let mut nodes = vec![0u8; 2 * NODE_BYTES as usize];
        nodes[1] = 1;
        let mut swapped = vec![0u8; 2 * NODE_BYTES as usize];
        swapped[NODE_BYTES as usize + 1] = 1;
        assert_ne!(node_words(&nodes), node_words(&swapped));
        let inboxes = [1u8, 0, 0, 0, 0, 0, 0, 0];
        let moved = [0u8, 0, 0, 0, 1, 0, 0, 0];
        assert_ne!(inbox_words(&inboxes, 1), inbox_words(&moved, 1));
        assert_ne!(inbox_words(&inboxes, 2), inbox_words(&moved, 2));
    }

    #[test]
    fn hashes_of_parts_and_hex() {
        let hash = sha256(&[b"a", b"b"]);
        assert_eq!(hash, sha256(&[b"ab"]));
        assert_eq!(hex(&hash).len(), 2 * HASH_BYTES);
        assert_eq!(hex(&[0x0F, 0xA0]), "0fa0");
    }
}
