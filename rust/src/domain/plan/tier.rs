//! What a plan decides: the tier a file runs in and the nodes of a chunk.

use std::fmt;
use std::ops::Range;

use crate::domain::format::Shape;

/// Where the graph data lives while it is processed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// Everything fits in one GPU chunk.
    Gpu,
    /// The whole graph is held in RAM and streamed to the GPU in chunks.
    Ram,
    /// The graph stays in the file and is streamed through RAM in chunks.
    File,
}

impl fmt::Display for Tier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Tier::Gpu => "gpu",
            Tier::Ram => "ram",
            Tier::File => "file",
        })
    }
}

/// The chosen tier and chunking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Storage tier.
    pub tier: Tier,
    /// Nodes per chunk (the last chunk may be shorter).
    pub chunk_nodes: u64,
    /// Number of chunks.
    pub chunk_count: u64,
    /// Bytes of the GPU's buffer for the view of a chunk's lists (binding 16): the largest view
    /// of the run's chunks and as much again for the lists to grow into ([`SECTION_RESERVE`]).
    /// 0 when the GPU holds no views (`create`).
    pub view_capacity: u64,
}

impl Plan {
    /// Node ranges of every chunk, in order; the last one may be shorter.
    pub fn chunks(&self, shape: Shape) -> impl Iterator<Item = Range<u64>> + use<> {
        let size = self.chunk_nodes;
        (0..self.chunk_count).map(move |i| i * size..((i + 1) * size).min(shape.nodes))
    }
}
