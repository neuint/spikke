//! A result served a piece at a time: digest words, records in RAM, or the unlinked copy of
//! the `file` tier.

use std::fs::File;

use crate::commands::replica::server::respond::{self, BYTES};
use crate::commands::replica::shared::Shared;
use crate::platform::link::Answer;
use crate::platform::size;

/// The most bytes asked for in one question: well under what the link carries in an answer.
pub const PIECE_BYTES: usize = 1 << 20;

impl Shared {
    pub(super) fn piece_of_words(
        &self,
        tick: Option<u64>,
        offset: Option<u64>,
        length: Option<u64>,
    ) -> Answer {
        let (Some(tick), Some(offset), Some(length)) = (tick, offset, length) else {
            return respond::error_answer(400, "words takes tick, offset and length");
        };
        let snapshot = self.state().snapshot.clone();
        match snapshot.filter(|snapshot| snapshot.tick == tick) {
            Some(snapshot) => piece(bytemuck::cast_slice(&snapshot.words), offset, length),
            None => respond::error_answer(409, "the result of that tick isn't held here"),
        }
    }

    pub(super) fn piece_of_state(
        &self,
        query: &str,
        tick: Option<u64>,
        offset: Option<u64>,
        length: Option<u64>,
    ) -> Answer {
        let (Some(tick), Some(offset), Some(length)) = (tick, offset, length) else {
            return respond::error_answer(400, "state takes tick, section, offset and length");
        };
        let snapshot = self.state().snapshot.clone();
        let Some(snapshot) = snapshot.filter(|snapshot| snapshot.tick == tick) else {
            return respond::error_answer(409, "the result of that tick isn't held here");
        };
        let wants = |section: &str| query.split('&').any(|pair| pair == section);
        if wants("section=inboxes") {
            piece(&snapshot.inboxes, offset, length)
        } else if wants("section=targets") {
            let Some(kept) = &snapshot.kept else {
                return piece(&snapshot.targets, offset, length);
            };
            // In the kept file after the records, to its end.
            let start = self.shape.total_bytes();
            match kept.metadata() {
                Ok(metadata) => {
                    let size = metadata.len().saturating_sub(start);
                    piece_of_file(kept, start, size, offset, length)
                }
                Err(err) => respond::error_answer(500, &format!("reading a kept result: {err}")),
            }
        } else if let (Some(kept), true) = (
            &snapshot.kept,
            wants("section=nodes") || wants("section=edges"),
        ) {
            let nodes = self.shape.node_section_bytes();
            let (start, size) = if wants("section=nodes") {
                (0, nodes)
            } else {
                (nodes, self.shape.edge_section_bytes())
            };
            piece_of_file(kept, start, size, offset, length)
        } else if wants("section=nodes") {
            piece(&snapshot.nodes, offset, length)
        } else if wants("section=edges") {
            piece(&snapshot.edges, offset, length)
        } else {
            respond::error_answer(400, "a section is nodes, inboxes, edges or targets")
        }
    }
}

/// A piece of the `size` bytes that start at `start` of `file`, as [`piece`] cuts one.
fn piece_of_file(file: &File, start: u64, size: u64, offset: u64, length: u64) -> Answer {
    use std::os::unix::fs::FileExt;
    let first = offset.min(size);
    let end = first
        .saturating_add(length.min(PIECE_BYTES as u64))
        .min(size);
    let mut body = vec![0u8; size::to_usize(end - first)];
    match file.read_exact_at(&mut body, start + first) {
        Ok(()) => Answer {
            status: 200,
            content_type: BYTES.to_string(),
            body,
        },
        Err(err) => respond::error_answer(500, &format!("reading a kept result: {err}")),
    }
}

/// Bytes `offset..offset + length` of `bytes`, at most [`PIECE_BYTES`] and what there is.
pub(super) fn piece(bytes: &[u8], offset: u64, length: u64) -> Answer {
    let start = (offset as usize).min(bytes.len());
    let end = start
        .saturating_add((length as usize).min(PIECE_BYTES))
        .min(bytes.len());
    Answer {
        status: 200,
        content_type: BYTES.to_string(),
        body: bytes[start..end].to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_stay_inside_what_there_is() {
        let bytes: Vec<u8> = (0..10).collect();
        assert_eq!(piece(&bytes, 2, 3).body, [2, 3, 4]);
        assert_eq!(piece(&bytes, 8, 100).body, [8, 9]);
        assert!(piece(&bytes, 50, 1).body.is_empty());
        assert!(piece(&bytes, u64::MAX, u64::MAX).body.is_empty());
    }
}
