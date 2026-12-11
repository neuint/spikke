//! What a tick made of one file, as numbers replicas can compare: the digest words the shader
//! sums on the GPU (`digest` in `shaders/bindings.wesl`), computed here on the host from the
//! same bytes, and the SHA-256 that names a result.
//!
//! The words are sums of one hash per neuron, a block of [`BLOCK_NODES`] neurons at a time, so
//! they don't depend on the order the GPU reached the neurons in. They catch faults and tell
//! which block differs; they are not a cryptographic hash, and what must not be forged (the
//! signals to other shards, a whole result) goes through SHA-256.

use aws_lc_rs::digest::{self, SHA256};

use crate::format::{EDGE_INFO_BYTES, INBOX_VALUE_BYTES, NODE_BYTES};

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
const EDGE_SALT: u32 = 0x6564_6765;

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

/// Families of blocks in the GPU's digest buffer: node records, inboxes, edges.
pub const FAMILIES: usize = 3;

/// Bytes of the GPU's digest buffer for a file of `nodes` nodes: the node blocks, then the
/// inbox blocks, then the edge blocks (zeros unless the model learns).
#[must_use]
pub fn buffer_bytes(nodes: u64) -> u64 {
    FAMILIES as u64 * block_count(nodes) * (BLOCK_WORDS * size_of::<u32>()) as u64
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
    let count = nodes.len() / NODE_BYTES as usize;
    let mut words = vec![0u32; block_count(count as u64) as usize * BLOCK_WORDS];
    add_node_words(&mut words, 0, nodes);
    words
}

/// Adds the node records `nodes`, the first of which is record `first` of the file, to the
/// node blocks `words` of the whole file: [`node_words`] a piece at a time.
pub fn add_node_words(words: &mut [u32], first: usize, nodes: &[u8]) {
    let node_bytes = NODE_BYTES as usize;
    for (n, record) in (first..).zip(nodes.chunks_exact(node_bytes)) {
        let mut h = mix(mix(NODE_SALT, n as u32), u32::from(record[0]));
        for at in (1..node_bytes).step_by(4) {
            h = mix(h, word_at(record, at));
        }
        add(words, n, h);
    }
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

/// The digest words of a file's edge section, `edges_per_node` records of `edge_bytes` bytes per
/// node: what `tick` sums for the same records when the model learns. Covers where each edge
/// leads, its version and its info bytes.
#[must_use]
pub fn edge_words(edges: &[u8], edges_per_node: u32, edge_bytes: u64) -> Vec<u32> {
    let per_node = edges_per_node as usize * edge_bytes as usize;
    let count = edges.len().checked_div(per_node).unwrap_or(0);
    let mut words = vec![0u32; block_count(count as u64) as usize * BLOCK_WORDS];
    add_edge_words(&mut words, 0, edges, edges_per_node, edge_bytes);
    words
}

/// Adds the edge records `edges` of whole nodes, the first of which is node `first` of the
/// file, to the edge blocks `words` of the whole file: [`edge_words`] a piece at a time.
pub fn add_edge_words(
    words: &mut [u32],
    first: usize,
    edges: &[u8],
    edges_per_node: u32,
    edge_bytes: u64,
) {
    let edge_bytes = edge_bytes as usize;
    let per_node = edges_per_node as usize * edge_bytes;
    if per_node == 0 {
        return;
    }
    let info_at = edge_bytes - EDGE_INFO_BYTES as usize;
    for (n, records) in (first..).zip(edges.chunks_exact(per_node)) {
        let mut h = mix(EDGE_SALT, n as u32);
        for record in records.chunks_exact(edge_bytes) {
            let mut to = [0u32; 5];
            for (coordinate, bytes) in to.iter_mut().zip(record[1..info_at].chunks_exact(2)) {
                *coordinate = u32::from(u16::from_le_bytes([bytes[0], bytes[1]]));
            }
            h = mix(h, to[0] | (to[1] << 16));
            h = mix(h, to[2] | (to[3] << 16));
            h = mix(h, to[4]);
            let info = &record[info_at..];
            let first_word = [record[0], info[0], info[1], info[2]];
            h = mix(h, u32::from_le_bytes(first_word));
            h = mix(h, u32::from(info[3]) | (u32::from(info[4]) << 8));
        }
        add(words, n, h);
    }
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
