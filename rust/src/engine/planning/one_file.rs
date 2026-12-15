//! The plan of a run of one file.

use crate::domain::format::Shape;
use crate::domain::plan::{self, Asks, Budgets, KeptLists, Plan};
use crate::domain::synapse_target::ListSizes;
use crate::engine::options::Options;
use crate::engine::planning::budgets;
use crate::platform::error;
use crate::platform::gpu::GpuLimits;

/// The nodes of the chunks [`plan::plan`] gives a file of `shape` whose lists are `file`, in
/// `budgets`, when its chunks' views take no GPU memory; 0 when not one node fits.
pub(super) fn chunk_without_views(
    shape: Shape,
    asks: Asks,
    file: &KeptLists,
    limits: &GpuLimits,
    budgets: &Budgets,
) -> u64 {
    plan::plan(
        shape,
        asks,
        &ListSizes::section_only(file.section),
        &file.barrier,
        limits,
        budgets,
    )
    .map_or(0, |plan| plan.chunk_nodes)
}

/// Resolves the budgets of `options` and plans the run of one file of `shape`, run by a model
/// that asks for `asks`, with the lists `lists` and barriers `barrier` (see [`plan::plan`]).
/// Returns the plan and the budgets it was made in.
pub fn plan_file(
    shape: Shape,
    asks: Asks,
    lists: &ListSizes,
    barrier: &plan::Barrier,
    limits: &GpuLimits,
    options: &Options,
) -> error::Result<(Plan, Budgets)> {
    let file = KeptLists {
        section: lists.section_bytes(),
        shape,
        barrier: *barrier,
    };
    let mut budgets = budgets::resolve_budgets(limits, options, &[file]);
    let mut chunks = None;
    if budgets::chunk_budgets() && options.gpu_budget.is_some() {
        let nodes = chunk_without_views(shape, asks, &file, limits, &budgets);
        budgets.gpu_bytes += plan::view_capacity(lists, nodes);
        chunks = Some(nodes);
    }
    let plan = plan::plan(shape, asks, lists, barrier, limits, &budgets)?;
    budgets::check_chunk_budgets(chunks, &plan)?;
    Ok((plan, budgets))
}
