//! The plans of the parts of a network run together: they share the budgets.

use crate::domain::format::Shape;
use crate::domain::plan::{self, Asks, Budgets, KeptLists, Plan};
use crate::domain::synapse_target::ListSizes;
use crate::engine::options::Options;
use crate::engine::planning::budgets;
use crate::engine::planning::one_file;
use crate::platform::error;
use crate::platform::gpu::GpuLimits;

/// Resolves the budgets of `options` and plans the run of the parts of a network together, the
/// part of `shapes[p]` with the lists `lists[p]`: they are on the GPU and in RAM at the same time.
/// Each keeps its section whole in RAM with room for it to double, and gets an equal share of
/// what those leave of the RAM budget for its chunks. On the GPU each gets an equal share of the
/// budget for its chunks, and its chunks' view buffers on top (`plan::view_capacity`), which
/// follow from the chunks: the largest share whose chunks and views together fit the budget.
/// Returns each part's plan and the budgets it was made in.
pub fn plan_parts(
    shapes: &[Shape],
    asks: Asks,
    lists: &[ListSizes],
    limits: &GpuLimits,
    options: &Options,
) -> error::Result<Vec<(Plan, Budgets)>> {
    let sections: Vec<u64> = lists.iter().map(ListSizes::section_bytes).collect();
    let files: Vec<KeptLists> = kept_parts(shapes, asks, &sections);
    let mut whole = budgets::resolve_budgets(limits, options, &files);
    let reserves: Vec<u64> = files
        .iter()
        .map(|file| budgets::reserved_ram(file, limits))
        .collect();
    let reserved = plan::check_sections_in_ram(&files, limits, whole.ram_bytes)?;
    let hooked = budgets::chunk_budgets();
    let share = shapes.len() as u64;
    let ram_share = (whole.ram_bytes - reserved) / share;
    let budgets_of = |part: usize, gpu_bytes: u64| Budgets {
        gpu_bytes,
        ram_bytes: ram_share + reserves[part],
    };
    // The nodes of each part's chunks in a GPU share of `gpu` bytes, views aside.
    let chunks_in = |gpu: u64| -> Vec<u64> {
        (0..shapes.len())
            .map(|part| {
                let file = &files[part];
                one_file::chunk_without_views(
                    shapes[part],
                    asks,
                    file,
                    limits,
                    &budgets_of(part, gpu),
                )
            })
            .collect()
    };
    let views_of = |chunks: &[u64]| -> u64 {
        lists
            .iter()
            .zip(chunks)
            .map(|(lists, &nodes)| plan::view_capacity(lists, nodes))
            .sum()
    };
    let mut asked = None;
    if hooked && options.gpu_budget.is_some() {
        let chunks = chunks_in(whole.gpu_bytes / share);
        whole.gpu_bytes += views_of(&chunks);
        asked = Some(chunks);
    }
    // The views grow with the chunks, and the chunks with the share: the largest share whose
    // chunks and views fit is found by bisection.
    let fits = |gpu: u64| {
        let chunks = gpu
            .saturating_mul(share)
            .saturating_add(views_of(&chunks_in(gpu)));
        chunks <= whole.gpu_bytes
    };
    let (mut gpu, mut too_large) = (0u64, whole.gpu_bytes / share + 1);
    while too_large - gpu > 1 {
        let middle = gpu + (too_large - gpu) / 2;
        if fits(middle) {
            gpu = middle;
        } else {
            too_large = middle;
        }
    }
    let chunks = chunks_in(gpu);
    let mut plans: Vec<(Plan, Budgets)> = Vec::with_capacity(shapes.len());
    for (part, &shape) in shapes.iter().enumerate() {
        let views = plan::view_capacity(&lists[part], chunks[part]);
        let budgets = budgets_of(part, gpu + views);
        let barrier = &files[part].barrier;
        let plan = plan::plan(shape, asks, &lists[part], barrier, limits, &budgets)?;
        budgets::check_chunk_budgets(asked.as_ref().map(|chunks| chunks[part]), &plan)?;
        plans.push((plan, budgets));
    }
    Ok(plans)
}

/// The lists of the parts of `shapes` run together by a model that asks for `asks`, whose sections
/// are `sections` bytes long: each with the barriers of a part ([`plan::Barrier::of_file`]).
pub fn kept_parts(shapes: &[Shape], asks: Asks, sections: &[u64]) -> Vec<KeptLists> {
    shapes
        .iter()
        .zip(sections)
        .map(|(&shape, &section)| KeptLists {
            section,
            shape,
            barrier: plan::Barrier::of_file(shape, asks),
        })
        .collect()
}
