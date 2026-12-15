//! `plan`: the tier and the chunk size of a file, from its shape, its lists, the GPU's limits
//! and the budgets.

use crate::domain::format::Shape;
use crate::domain::plan::asks::Asks;
use crate::domain::plan::barrier::Barrier;
use crate::domain::plan::budgets::Budgets;
use crate::domain::plan::chunks;
use crate::domain::plan::list_room::{self, KeptLists};
use crate::domain::plan::node_bytes;
use crate::domain::plan::refusal::NoChunk;
use crate::domain::plan::tier::{Plan, Tier};
use crate::domain::synapse_target::ListSizes;
use crate::platform::error;
use crate::platform::gpu::GpuLimits;

/// Host bytes the chunks of `plan` take of the RAM budget for a file of `shape`, run by a model
/// that asks for `asks`, besides the lists: a tick's edits and synapses to add, and in the `gpu`
/// and `ram` tiers the whole graph and the copies of a chunk, in the `file` tier the copies of a
/// chunk. What [`plan`] fits in the budget less the lists.
#[must_use]
pub fn chunks_ram(shape: Shape, asks: Asks, limits: &GpuLimits, plan: &Plan) -> u64 {
    let held = node_bytes::edit_host_bytes(shape, asks.changes)
        .saturating_add(node_bytes::connect_host_bytes(shape, asks.connects));
    let copies = plan
        .chunk_nodes
        .saturating_mul(node_bytes::host_bytes_per_node(
            shape, asks, limits, plan.tier,
        ));
    let graph = if plan.tier == Tier::File {
        0
    } else {
        shape.total_bytes()
    };
    held.saturating_add(copies).saturating_add(graph)
}

/// Chooses the tier and chunk size for `shape`, run by a model whose neurons ask for what `asks`
/// says in a tick (edits of synapses, a synapse to add), with the lists `lists` (the file's
/// `synapseTarget` section; for `create` [`ListSizes::section_only`] of the section it builds)
/// and barriers `barrier` ([`Barrier::NONE`] for `create`). The section is kept whole in RAM for the whole run, with as
/// much again for it to grow into ([`SECTION_RESERVE`]), and what the barriers hold of it
/// ([`list_reserve`]); on memory the GPU shares with the host, the section twice, for the GPU's
/// views are RAM too. The GPU holds only
/// the view of the chunk it runs: a chunk's GPU bytes are its buffers and a view buffer of twice
/// the largest view of the run's chunks ([`view_capacity`]), which one binding must hold. A
/// tick's edits and synapses to add are held in host memory whole, in every tier: the chunks get
/// the RAM budget less them and the section's reserve.
pub fn plan(
    shape: Shape,
    asks: Asks,
    lists: &ListSizes,
    barrier: &Barrier,
    limits: &GpuLimits,
    budgets: &Budgets,
) -> error::Result<Plan> {
    let section = lists.section_bytes();
    let kept = KeptLists {
        section,
        shape,
        barrier: *barrier,
    };
    let reserved_ram = list_room::check_sections_in_ram(&[kept], limits, budgets.ram_bytes)?;
    // What a tick's barrier holds of what the neurons asked for.
    let held = node_bytes::edit_host_bytes(shape, asks.changes)
        .saturating_add(node_bytes::connect_host_bytes(shape, asks.connects));
    let for_chunks = Budgets {
        gpu_bytes: budgets.gpu_bytes,
        ram_bytes: (budgets.ram_bytes - reserved_ram).saturating_sub(held),
    };
    let host_bytes = |tier: Tier| node_bytes::host_bytes_per_node(shape, asks, limits, tier);
    let planned = |tier: Tier, chunk_nodes: u64| Plan {
        tier,
        chunk_nodes,
        chunk_count: shape.nodes.div_ceil(chunk_nodes),
        view_capacity: chunks::view_capacity(lists, chunk_nodes),
    };

    let ram_cap = chunks::chunk_capacity(
        shape,
        asks,
        lists,
        limits,
        &for_chunks,
        host_bytes(Tier::Ram),
    );
    if let Ok(cap) = ram_cap
        && shape.total_bytes() as u128 + cap as u128 * host_bytes(Tier::Ram) as u128
            <= for_chunks.ram_bytes as u128
    {
        let tier = if cap == shape.nodes {
            Tier::Gpu
        } else {
            Tier::Ram
        };
        return Ok(planned(tier, cap));
    }

    let file_cap = chunks::chunk_capacity(
        shape,
        asks,
        lists,
        limits,
        &for_chunks,
        host_bytes(Tier::File),
    );
    match file_cap {
        Ok(cap) => Ok(planned(Tier::File, cap)),
        Err(bound) => {
            let refused = NoChunk {
                shape,
                asks,
                lists,
                barrier,
                limits,
                budgets,
                reserved_ram,
                held,
            };
            Err(refused.message(bound).into())
        }
    }
}

#[cfg(test)]
mod lists_tests;
#[cfg(test)]
mod views_tests;

#[cfg(test)]
mod asks_tests;

#[cfg(test)]
mod tier_tests;
