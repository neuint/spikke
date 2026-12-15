//! Why no chunk fits: what a plan says when the budgets or the GPU's limits can't hold one node.

use crate::domain::format::Shape;
use crate::domain::plan::asks::Asks;
use crate::domain::plan::barrier::Barrier;
use crate::domain::plan::budgets::Budgets;
use crate::domain::plan::chunks::{self, Bound};
use crate::domain::plan::node_bytes;
use crate::domain::plan::tier::Tier;
use crate::domain::synapse_target::ListSizes;
use crate::platform::gpu::GpuLimits;

/// A plan that can't hold a chunk of one node, in any tier: what was asked of it, and what the
/// lists and a tick's barrier took of the RAM budget before the chunks.
pub(super) struct NoChunk<'plan> {
    pub(super) shape: Shape,
    pub(super) asks: Asks,
    pub(super) lists: &'plan ListSizes,
    pub(super) barrier: &'plan Barrier,
    pub(super) limits: &'plan GpuLimits,
    pub(super) budgets: &'plan Budgets,
    /// What the run keeps of the RAM budget for its lists.
    pub(super) reserved_ram: u64,
    /// What a tick's barrier holds in host memory of what the neurons asked for.
    pub(super) held: u64,
}

impl NoChunk<'_> {
    /// The error: which bound one node passes, `bound`, with the numbers and the option that
    /// raises it.
    pub(super) fn message(&self, bound: Bound) -> String {
        let (shape, asks, limits, budgets) = (self.shape, self.asks, self.limits, self.budgets);
        let (reserved_ram, held) = (self.reserved_ram, self.held);
        let changes = asks.changes;
        // What errors call what a tick's barrier holds.
        let asked = match (changes > 0, asks.connects) {
            (true, false) => format!("a tick's edits of synapses (CHANGES = {changes})"),
            (false, true) => "a tick's synapses to add (connect)".to_string(),
            _ => format!(
                "a tick's edits of synapses (CHANGES = {changes}), its synapses to add (connect)"
            ),
        };
        let edge_bytes = shape.edge_bytes().saturating_mul(shape.edges_per_node);
        let host_bytes = node_bytes::host_bytes_per_node(shape, asks, limits, Tier::File);
        let views = chunks::view_capacity(self.lists, 1);
        let kept = if self.barrier.ticks {
            "the synapseTarget section, room for it to double and what a barrier holds of it, \
             kept for the run,"
        } else {
            "the synapseTarget section the new file is built with,"
        };
        match bound {
            Bound::Binding => format!(
                "one node's edges need {edge_bytes} bytes, more than the GPU's per-buffer limit of {}",
                limits.binding_cap
            ),
            Bound::ListsBinding => format!(
                "the incoming lists of one node and room for them to double, on the GPU with \
                 its chunk, need {views} bytes, more than the GPU's per-buffer limit of {}",
                limits.binding_cap
            ),
            Bound::Gpu if views > 0 => format!(
                "the incoming lists of one node and room for them to double, on the GPU with \
                 its chunk, and one node need {views} + {} bytes, more than the GPU budget of \
                 {} (pass --gpu-budget)",
                node_bytes::gpu_bytes_of_chunk(shape, asks, 1),
                budgets.gpu_bytes
            ),
            Bound::Gpu => format!(
                "one node needs {} bytes, more than the GPU budget of {}",
                node_bytes::gpu_bytes_of_chunk(shape, asks, 1),
                budgets.gpu_bytes
            ),
            Bound::Ram if reserved_ram > 0 && held == 0 => format!(
                "{kept} and one node need {reserved_ram} + {host_bytes} bytes of host memory, \
                 more than the RAM budget of {} (pass --ram-budget)",
                budgets.ram_bytes
            ),
            Bound::Ram if reserved_ram > 0 => format!(
                "{kept} {asked} and one node need {reserved_ram} + {held} + {host_bytes} bytes of \
                 host memory, more than the RAM budget of {} (pass --ram-budget)",
                budgets.ram_bytes
            ),
            Bound::Ram if held > 0 => format!(
                "{asked} and one node need {held} + {host_bytes} bytes of host memory, more than \
                 the RAM budget of {} (pass --ram-budget)",
                budgets.ram_bytes
            ),
            Bound::Ram => format!(
                "one node needs {host_bytes} bytes of host memory, more than the RAM budget of {} \
                 (pass --ram-budget)",
                budgets.ram_bytes
            ),
        }
    }
}
