//! The largest chunk a budget holds: its buffers within the GPU budget and every binding
//! within the GPU's limits, with the view of its lists.

use crate::domain::format::{NODE_BYTES, Shape};
use crate::domain::plan::asks::Asks;
use crate::domain::plan::budgets::Budgets;
use crate::domain::plan::list_room::SECTION_RESERVE;
use crate::domain::plan::node_bytes;
use crate::domain::synapse_target::ListSizes;
use crate::platform::gpu::GpuLimits;

/// Chunks hold a multiple of this many nodes (except a single chunk, or chunks that can't hold
/// even this many).
const CHUNK_ALIGNMENT: u64 = 4;

/// GPU bytes of the view buffer of chunks of `chunk_nodes` nodes of a file whose lists are
/// `lists`: their largest view, and as much again for the lists to grow into. 0 without views.
#[must_use]
pub fn view_capacity(lists: &ListSizes, chunk_nodes: u64) -> u64 {
    lists
        .largest_view(chunk_nodes)
        .saturating_mul(SECTION_RESERVE)
}

/// Bytes a chunk's view of `view` bytes may grow by in a view buffer of `view_capacity` bytes
/// ([`view_capacity`]): what the GPU holds for the chunk's lists past them now.
#[must_use]
pub fn view_room(view_capacity: u64, view: u64) -> u64 {
    view_capacity.saturating_sub(view)
}

/// The largest chunk whose GPU bytes, with its view buffer ([`view_capacity`]), fit `budget`
/// and whose view buffer fits one binding of `binding_cap` bytes; 0 if not even one node does.
/// The staging buffer grows with the chunk up to its bound, and the largest view with it
/// (`ListSizes::largest_view`), so the bytes grow with the chunk: a bisection finds it.
fn chunk_in_gpu_budget(
    shape: Shape,
    asks: Asks,
    lists: &ListSizes,
    budget: u64,
    binding_cap: u64,
) -> u64 {
    let fits_in = |nodes: u64| {
        let views = view_capacity(lists, nodes);
        views <= binding_cap
            && node_bytes::gpu_bytes_of_chunk(shape, asks, nodes).saturating_add(views) <= budget
    };
    // No chunk is larger than the file.
    let most = (budget / node_bytes::gpu_bytes_per_node(shape, asks)).min(shape.nodes);
    let (mut fits, mut too_large) = (0u64, most + 1);
    while too_large - fits > 1 {
        let middle = fits + (too_large - fits) / 2;
        if fits_in(middle) {
            fits = middle;
        } else {
            too_large = middle;
        }
    }
    fits
}

/// Which bound limits the chunk size.
#[derive(Clone, Copy)]
pub(super) enum Bound {
    Binding,
    /// The view buffer of a chunk of one node is past one binding.
    ListsBinding,
    Gpu,
    Ram,
}

/// Largest chunk (in nodes) allowed by each bound, or the first bound that is zero.
pub(super) fn chunk_capacity(
    shape: Shape,
    asks: Asks,
    lists: &ListSizes,
    limits: &GpuLimits,
    budgets: &Budgets,
    host_bytes_per_node: u64,
) -> Result<u64, Bound> {
    let edge_bytes = shape.edge_bytes().saturating_mul(shape.edges_per_node);
    let outbox_bytes = node_bytes::outbox_bytes_per_node(shape);
    let by_nodes = limits.binding_cap / NODE_BYTES;
    // The outbox, the edit outbox and the connect outbox are buffers too, and may be larger per
    // node than the edges. The staging buffer is never larger than the edges.
    let by_edges = limits
        .binding_cap
        .checked_div(
            edge_bytes
                .max(outbox_bytes)
                .max(node_bytes::edit_bytes_per_node(shape, asks.changes))
                .max(node_bytes::connect_bytes_per_node(shape, asks.connects)),
        )
        .unwrap_or(u64::MAX);
    let by_gpu = chunk_in_gpu_budget(shape, asks, lists, budgets.gpu_bytes, limits.binding_cap);
    let by_ram = budgets.ram_bytes / host_bytes_per_node;
    if by_nodes == 0 || by_edges == 0 {
        return Err(Bound::Binding);
    }
    if view_capacity(lists, 1) > limits.binding_cap {
        return Err(Bound::ListsBinding);
    }
    if by_gpu == 0 {
        return Err(Bound::Gpu);
    }
    if by_ram == 0 {
        return Err(Bound::Ram);
    }
    // Chunks of a multiple of 4 nodes start on a word boundary of both sections (17-byte nodes,
    // edges of 8 to 16 bytes), so they never split a word. A single chunk has no inner boundaries, and a cap below
    // 4 can't be rounded down.
    let cap = by_nodes
        .min(by_edges)
        .min(by_gpu)
        .min(by_ram)
        .min(shape.nodes);
    Ok(if cap == shape.nodes || cap < CHUNK_ALIGNMENT {
        cap
    } else {
        cap / CHUNK_ALIGNMENT * CHUNK_ALIGNMENT
    })
}
