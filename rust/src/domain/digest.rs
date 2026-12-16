//! What a tick made of one file, as numbers replicas can compare: the digest words the shader
//! sums on the GPU (`digest` in `shaders/core/bindings.wesl`), computed here on the host from the
//! same bytes.
//!
//! The words are sums of one hash per neuron, a block of [`BLOCK_NODES`] neurons at a time, so
//! they don't depend on the order the GPU reached the neurons in. They catch faults and tell
//! which block differs; they are not a cryptographic hash, and what must not be forged (the
//! signals to other shards, a whole result) goes through SHA-256 (`platform::hash`).

use crate::domain::format::{EDGE_INFO_BYTES, INBOX_VALUE_BYTES, NODE_BYTES};
use crate::domain::synapse_target::SynapseTargets;

/// Nodes summed into one block; `DIGEST_BLOCK_SIZE` in `shaders/core/constants.wesl`.
pub const BLOCK_NODES: u64 = 1024;

/// Words of one block's sum; `DIGEST_WORDS` in `shaders/core/constants.wesl`.
pub const BLOCK_WORDS: usize = 4;

/// What starts the hash of a node record and of a node's inbox; the same in `graph.wesl`.
const NODE_SALT: u32 = 0x6E6F_6465;

const INBOX_SALT: u32 = 0x696E_626F;

const EDGE_SALT: u32 = 0x6564_6765;

/// What starts the hash of a node's incoming list ([`target_words`]); the host's only.
const TARGET_SALT: u32 = 0x7472_6774;

/// `mix` of `shaders/core/api.wesl`.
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
/// inbox blocks, then the edge blocks.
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
/// node: what `tick` sums for the same records. Covers where each edge leads, its version and
/// its info bytes.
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
            // A coordinate for each dimension the space uses, as `tick` mixes them.
            for bytes in record[1..info_at].chunks_exact(2) {
                h = mix(h, u32::from(u16::from_le_bytes([bytes[0], bytes[1]])));
            }
            let info = &record[info_at..];
            let first_word = [record[0], info[0], info[1], info[2]];
            h = mix(h, u32::from_le_bytes(first_word));
            h = mix(h, u32::from(info[3]) | (u32::from(info[4]) << 8));
        }
        add(words, n, h);
    }
}

/// The digest words of a file's lists (`synapseTarget`), whose first record is node
/// `first_node` of the space: for each record, the hash of its node and of every entry of its
/// list in list order (the source's index in the space and the synapse's index), summed into the
/// record's block. Of the lists, not of the bytes: where an entry is in the heap, and the holes,
/// don't show. Computed on the host only, of the lists as they are when a tick starts (no tick
/// changes them: the barrier does).
#[must_use]
pub fn target_words(targets: &SynapseTargets, first_node: u64) -> Vec<u32> {
    let nodes = targets.node_count();
    let dimensions = targets.dimensions();
    let mut words = vec![0u32; block_count(nodes) as usize * BLOCK_WORDS];
    for record in 0..nodes {
        // The node's index in the space, its low word as the other families mix theirs.
        let mut h = mix(TARGET_SALT, (first_node + record) as u32);
        for entry in targets.entries(record) {
            // A source outside the space is in no list a run made: it hashes as no node does.
            let source = dimensions.index_of(&entry.source).unwrap_or(u64::MAX);
            h = mix(h, source as u32);
            h = mix(h, (source >> 32) as u32);
            h = mix(h, entry.index);
        }
        add(&mut words, record as usize, h);
    }
    words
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
    fn target_words_are_the_same_for_any_heap_layout() {
        use crate::domain::format::{Dimensions, MAX_DIMENSIONS, Position, Shape};
        use crate::domain::synapse_target::SynapseTargets;

        let shape = Shape::try_new(Dimensions::try_new(&[5]).unwrap(), 2).unwrap();
        let at = |first: u32| -> Position {
            let mut position: Position = [0; MAX_DIMENSIONS];
            position[0] = first;
            position
        };
        // Node 0 lists (3, 0) then (4, 1), node 2 lists (1, 0).
        let mut one = SynapseTargets::new(shape);
        one.append(0, &at(3), 0);
        one.append(2, &at(1), 0);
        one.append(0, &at(4), 1);
        // The same lists appended in another order, after an entry that left a hole.
        let mut other = SynapseTargets::new(shape);
        other.append(2, &at(2), 1);
        other.append(2, &at(1), 0);
        other.remove(2, &at(2), 1).expect("in the list");
        other.append(0, &at(3), 0);
        other.append(0, &at(4), 1);
        assert_ne!(one.as_bytes(), other.as_bytes(), "other bytes");
        let words = target_words(&one, 0);
        assert_eq!(words.len(), BLOCK_WORDS, "one block of 5 nodes");
        assert_eq!(words, target_words(&other, 0));
        // Another entry, another order within a list, or other nodes of the space: other words.
        let mut changed = one.clone();
        changed.remove(0, &at(4), 1).expect("in the list");
        changed.append(0, &at(4), 0);
        assert_ne!(target_words(&changed, 0), words);
        let mut reordered = SynapseTargets::new(shape);
        reordered.append(0, &at(4), 1);
        reordered.append(2, &at(1), 0);
        reordered.append(0, &at(3), 0);
        assert_ne!(target_words(&reordered, 0), words);
        assert_ne!(target_words(&one, 5), words);
        assert_eq!(
            target_words(&SynapseTargets::new(shape), 0),
            target_words(&SynapseTargets::new(shape), 0)
        );
    }
}
