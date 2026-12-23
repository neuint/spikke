//! What a model asks of a run: its inbox channels, the edits its nodes may ask for, and
//! whether they add edges.

use crate::domain::model::Model;

/// What the nodes of a model may ask for in a tick besides their own records, which the GPU
/// leaves in outboxes for the host until the barrier: the edits of edges of `change` and the
/// edge to add of `connect`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Asks {
    /// Edits of edges each node may ask for: the model's `CHANGES`, 0 without `change`.
    pub changes: u32,
    /// Whether each node may ask for an edge to add: the model declares `connect`.
    pub connects: bool,
}

impl From<&Model> for Asks {
    fn from(model: &Model) -> Asks {
        Asks {
            changes: model.changes,
            connects: model.connects,
        }
    }
}
