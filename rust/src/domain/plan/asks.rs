//! What a model asks of a run: its inbox channels, the edits its nodes may ask for, and
//! whether they add synapses.

use crate::domain::model::Model;

/// What the neurons of a model may ask for in a tick besides their own records, which the GPU
/// leaves in outboxes for the host until the barrier: the edits of synapses of `change` and the
/// synapse to add of `connect`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Asks {
    /// Edits of synapses each neuron may ask for: the model's `CHANGES`, 0 without `change`.
    pub changes: u32,
    /// Whether each neuron may ask for a synapse to add: the model declares `connect`.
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
