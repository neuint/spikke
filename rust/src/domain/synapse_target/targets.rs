//! `SynapseTargets`: the host's copy of the section, and the words it is read and written by.

use crate::domain::format::{Dimensions, Shape};
use crate::domain::synapse_target::layout::{self, INDEX_BYTES};
use crate::domain::synapse_target::located::Located;

/// The `synapseTarget` section of one file.
#[derive(Clone, Debug)]
pub struct SynapseTargets {
    pub(super) bytes: Vec<u8>,
    pub(super) nodes: u64,
    pub(super) dimensions: Dimensions,
    /// The node of the space that the file's first record is.
    pub(super) first_node: u64,
    /// `EDGES` of the network: the synapses of each source.
    pub(super) edges: u64,
    /// A cache of the lists: where each synapse is ([`Located`]). Built by the first barrier
    /// with changes, then kept up to date by `append` and `remove`. Entries added by `connect`
    /// aren't in it.
    pub(super) located: Option<Located>,
    /// How many entries the lists hold: the heap less the holes.
    pub(super) live: u64,
    /// Whether the bytes changed since they were read from a file or last written to one.
    pub(super) changed: bool,
}

impl PartialEq for SynapseTargets {
    /// Equal when the bytes are: the cache says nothing the bytes don't.
    fn eq(&self, other: &SynapseTargets) -> bool {
        self.bytes == other.bytes
            && self.nodes == other.nodes
            && self.dimensions == other.dimensions
            && self.first_node == other.first_node
    }
}

impl Eq for SynapseTargets {}

impl SynapseTargets {
    /// A section of empty lists for the nodes of `shape`.
    #[must_use]
    pub fn new(shape: Shape) -> SynapseTargets {
        let heads: u64 = layout::heads_bytes(shape.nodes);
        let mut bytes: Vec<u8> = vec![0; Self::index(heads)];
        bytes[..8].copy_from_slice(&heads.to_le_bytes());
        SynapseTargets {
            bytes,
            nodes: shape.nodes,
            dimensions: shape.dimensions,
            first_node: shape.first_node,
            edges: shape.edges_per_node,
            located: None,
            live: 0,
            changed: true,
        }
    }

    /// Offset of the link inside an entry.
    pub(super) fn next_offset(&self) -> u64 {
        self.dimensions.edge_to_bytes() + INDEX_BYTES
    }

    pub(super) fn index(bytes: u64) -> usize {
        usize::try_from(bytes).expect("a section that fits in memory has a byte count in usize")
    }

    pub(super) fn read_u64(&self, at: u64) -> u64 {
        let start: usize = Self::index(at);
        let word: [u8; 8] = self.bytes[start..start + 8].try_into().expect("8 bytes");
        u64::from_le_bytes(word)
    }

    pub(super) fn write_u64(&mut self, at: u64, value: u64) {
        let start: usize = Self::index(at);
        self.bytes[start..start + 8].copy_from_slice(&value.to_le_bytes());
    }

    /// The whole section as it goes in a file.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Whether the section changed since it was read from its file, or last written to it
    /// ([`SynapseTargets::set_written`]); a new one has never been written.
    #[must_use]
    pub fn is_changed(&self) -> bool {
        self.changed
    }

    /// Records that the file holds the section as it is now.
    pub fn set_written(&mut self) {
        self.changed = false;
    }

    /// Records that the file doesn't hold the section as it is now: for one that came from
    /// elsewhere than the file, such as another replica's result.
    pub fn mark_changed(&mut self) {
        self.changed = true;
    }

    /// The number of lists: the nodes of the file.
    #[must_use]
    pub fn node_count(&self) -> u64 {
        self.nodes
    }

    /// The space the sources of the entries are positions of.
    #[must_use]
    pub fn dimensions(&self) -> Dimensions {
        self.dimensions
    }

    /// The free pointer: how many bytes of the section are in use.
    #[must_use]
    pub fn used_bytes(&self) -> u64 {
        self.read_u64(0)
    }
}
