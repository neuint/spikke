//! The budgets of a run: those the options give or the defaults, the lists' share of them, and
//! the test hook that makes the budgets given those of the chunks.

use std::env;

use crate::domain::plan::{self, Budgets, KeptLists, Plan};
use crate::engine::options::Options;
use crate::platform::error;
use crate::platform::gpu::GpuLimits;
use crate::platform::system;

/// The most bytes a `synapseTarget` section of `section` bytes when a run starts may take in the
/// run: itself and the room the plan reserves in RAM for it to grow ([`plan::section_room`]).
#[must_use]
pub fn section_cap(section: u64) -> u64 {
    section.saturating_add(plan::section_room(section))
}

/// Test-only environment hook: the budgets the options give are those of the chunks, and the
/// run adds what it keeps for the lists on top of each one given, so a budget forces a tier
/// whatever the lists of the files: to the RAM budget the lists' reserve (`plan::list_reserve`:
/// the section with its room, and what the barriers hold of it), to the GPU budget the view
/// buffers of the chunks planned in the budgets given (`plan::view_capacity`); `create` of a part
/// the most its section may take, every synapse of the network leading into it. The run then
/// checks that its chunks are those. The end-to-end tests set it for their runs; never set it in
/// real runs.
const CHUNK_BUDGETS: &str = "SPIKKE_TEST_CHUNK_BUDGETS";

/// Whether [`CHUNK_BUDGETS`] is set.
pub fn chunk_budgets() -> bool {
    env::var_os(CHUNK_BUDGETS).is_some()
}

/// Host bytes the lists of `file` take for a run (`plan::list_reserve`).
pub(super) fn reserved_ram(file: &KeptLists, limits: &GpuLimits) -> u64 {
    plan::list_reserve(file.section, file.shape, &file.barrier, limits)
}

/// The budgets of `options` on a GPU of `limits`, for a run of the files whose lists are `files`;
/// with [`CHUNK_BUDGETS`], a RAM budget given holds their reserve on top.
pub(super) fn resolve_budgets(
    limits: &GpuLimits,
    options: &Options,
    files: &[KeptLists],
) -> Budgets {
    let mut budgets = Budgets::resolve(
        limits,
        system::total_ram_bytes(),
        options.ram_budget,
        options.gpu_budget,
    );
    if chunk_budgets() && options.ram_budget.is_some() {
        let reserved: u64 = files.iter().map(|file| reserved_ram(file, limits)).sum();
        budgets.ram_bytes += reserved;
    }
    budgets
}

/// Refuses a run of the files whose lists are `files` (the lengths of their sections from their
/// headers) when the lists pass the RAM budget (`plan::check_sections_in_ram`, the plan's own
/// check: the sections, their room and what the barriers hold of them): before any list is read,
/// for the lists of a file past the budget would be read whole into RAM first.
pub fn check_lists_fit_ram(
    files: &[KeptLists],
    limits: &GpuLimits,
    options: &Options,
) -> error::Result<()> {
    let budgets = resolve_budgets(limits, options, files);
    plan::check_sections_in_ram(files, limits, budgets.ram_bytes).map(|_| ())
}

/// With [`CHUNK_BUDGETS`], refuses a plan whose chunks aren't `chunks`, those of the budgets the
/// options gave.
pub(super) fn check_chunk_budgets(chunks: Option<u64>, plan: &Plan) -> error::Result<()> {
    match chunks {
        Some(nodes) if nodes != plan.chunk_nodes => Err(format!(
            "{CHUNK_BUDGETS}: the budgets give chunks of {nodes} nodes, and with the lists on top \
             of {}",
            plan.chunk_nodes
        )
        .into()),
        _ => Ok(()),
    }
}
