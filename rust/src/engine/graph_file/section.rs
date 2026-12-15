//! The sections of a graph file.

/// One of the three data sections of a graph file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    /// The node records.
    Nodes,
    /// The edge records.
    Edges,
    /// What the nodes were sent and haven't read yet: `channels` `i32` values per node.
    Inboxes,
    /// The `synapseTarget` section: for each node, the list of the synapses that lead to it.
    Targets,
}

impl Section {
    pub(super) fn label(self) -> &'static str {
        match self {
            Section::Nodes => "node",
            Section::Edges => "edge",
            Section::Inboxes => "inbox",
            Section::Targets => "synapseTarget",
        }
    }
}
