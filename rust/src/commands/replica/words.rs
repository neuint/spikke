//! The digest words of a result: what a vote names, and the blocks of a state that differ
//! from it.

use std::ops::Range;

use crate::domain::digest;
use crate::domain::format::{NODE_BYTES, Shape};
use crate::domain::vote::Vote;
use crate::engine::graph_file::{GraphFile, Section};
use crate::engine::sections::IO_SLICE_BYTES;
use crate::platform::error;
use crate::platform::hash;
use crate::platform::size;

/// The hash of one family of a result's digest words (node, inbox or edge blocks).
pub(super) fn words_hash(words: &[u32]) -> hash::Hash {
    hash::sha256(&[bytemuck::cast_slice(words)])
}

/// Bytes of the whole result of a tick of a shard of `shape`: its node and edge records and its
/// inboxes.
pub(super) fn result_bytes(shape: Shape) -> u64 {
    shape.total_bytes() + shape.inbox_section_bytes()
}

/// The digest words of a result made of `nodes`, `inboxes` and `edges`, when they are those
/// the committed `vote` names. `None` when they aren't.
pub(super) fn verified_words(
    shape: Shape,
    vote: &Vote,
    nodes: &[u8],
    inboxes: &[u8],
    edges: &[u8],
) -> Option<Vec<u32>> {
    let mut words = digest::node_words(nodes);
    let family = words.len();
    let voted = &vote.components;
    if words_hash(&words) != voted.nodes {
        return None;
    }
    words.extend(digest::inbox_words(inboxes, shape.channels));
    if words_hash(&words[family..]) != voted.inboxes {
        return None;
    }
    words.extend(digest::edge_words(
        edges,
        shape.edges_per_node as u32,
        shape.edge_bytes(),
    ));
    (words.len() == 3 * family && words_hash(&words[2 * family..]) == voted.edges).then_some(words)
}

/// The digest words of the records in `file` and of `inboxes`, as [`ChunkProcessor::seal`]
/// gives them. Reads the node and the edge section a slice at a time.
pub(super) fn words_in_file(
    file: &GraphFile,
    shape: Shape,
    inboxes: &[u8],
) -> error::Result<Vec<u32>> {
    let family = digest::block_count(shape.nodes) as usize * digest::BLOCK_WORDS;
    let mut words = vec![0u32; digest::FAMILIES * family];
    let per_edge_node = shape.edges_per_node * shape.edge_bytes();
    let sections = [
        (0, Section::Nodes, NODE_BYTES),
        (2, Section::Edges, per_edge_node),
    ];
    for (index, section, per_node) in sections {
        if per_node == 0 {
            continue;
        }
        let slice_nodes = (IO_SLICE_BYTES as u64 / per_node).max(1);
        let mut buf: Vec<u8> = Vec::new();
        let mut first = 0u64;
        while first < shape.nodes {
            let count = slice_nodes.min(shape.nodes - first);
            buf.resize(size::to_usize(count * per_node), 0);
            file.read_at(section, first * per_node, &mut buf)?;
            let into = &mut words[index * family..(index + 1) * family];
            if section == Section::Nodes {
                digest::add_node_words(into, first as usize, &buf);
            } else {
                let edges = shape.edges_per_node as u32;
                digest::add_edge_words(into, first as usize, &buf, edges, shape.edge_bytes());
            }
            first += count;
        }
    }
    words[family..2 * family].copy_from_slice(&digest::inbox_words(inboxes, shape.channels));
    Ok(words)
}

/// The runs of consecutive blocks whose digest words differ between `own` and `theirs`, two
/// families of the same length.
pub(super) fn differing_blocks(own: &[u32], theirs: &[u32]) -> Vec<Range<u64>> {
    let mut runs: Vec<Range<u64>> = Vec::new();
    let blocks = own
        .chunks_exact(digest::BLOCK_WORDS)
        .zip(theirs.chunks_exact(digest::BLOCK_WORDS));
    for (block, (own, theirs)) in (0u64..).zip(blocks) {
        if own == theirs {
            continue;
        }
        match runs.last_mut() {
            Some(run) if run.end == block => run.end = block + 1,
            _ => runs.push(block..block + 1),
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_that_differ_come_as_runs() {
        let own: Vec<u32> = (0..6 * digest::BLOCK_WORDS as u32).collect();
        assert!(differing_blocks(&own, &own).is_empty());
        let mut theirs = own.clone();
        for block in [1, 2, 5] {
            theirs[block * digest::BLOCK_WORDS + 3] ^= 1;
        }
        assert_eq!(differing_blocks(&own, &theirs), [1..3, 5..6]);
    }
}
