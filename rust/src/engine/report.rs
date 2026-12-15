//! What a run prints about itself on stdout: the graph, the model, the plan, and how it ended.

use std::path::Path;

use crate::domain::format::{NODE_BYTES, Shape, Shard};
use crate::domain::plan::{self, Budgets, Plan};
use crate::engine::options::Options;
use crate::platform::progress;

/// Prints the size of the graph in `path` and which part of which network it is.
pub fn print_graph(path: &Path, shape: Shape) {
    println!(
        "{}: {} nodes ({} space) × {} edges per node = {}",
        path.display(),
        shape.nodes,
        shape.dimensions,
        shape.edges_per_node,
        progress::human_bytes(shape.total_bytes())
    );
    if shape.shard == Shard::WHOLE {
        println!("network {:016x}", shape.network);
    } else {
        println!(
            "network {:016x}, shard {}: nodes {}..{} of {}",
            shape.network,
            shape.shard,
            shape.first_node,
            shape.first_node + shape.nodes,
            shape.dimensions.node_count()
        );
    }
}

/// Prints the model of a graph and the `tick` the network is at.
pub fn print_model(shape: Shape, options: &Options, tick: u64) {
    let model = match &options.model {
        Some(path) => path.display().to_string(),
        None => "built-in".to_string(),
    };
    println!(
        "model: {model} ({:016x}), {} inbox values per node ({} of inboxes), at tick {tick}",
        shape.model,
        shape.channels,
        progress::human_bytes(shape.inbox_section_bytes())
    );
    if shape.setup != 0 {
        println!("set-up: {:016x}", shape.setup);
    }
}

/// Prints the tier and chunking chosen for a graph within `budgets`.
pub fn print_plan(plan: &Plan, budgets: &Budgets, shape: Shape) {
    let bytes_per_node = NODE_BYTES + shape.edges_per_node * shape.edge_bytes();
    println!(
        "tier: {} (RAM budget {}, GPU budget {}), {} per chunk, {} chunks",
        plan.tier,
        progress::human_bytes(budgets.ram_bytes),
        progress::human_bytes(budgets.gpu_bytes),
        progress::human_bytes(plan.chunk_nodes * bytes_per_node),
        plan.chunk_count
    );
    if plan.view_capacity > 0 {
        let largest = plan.view_capacity / plan::SECTION_RESERVE;
        println!(
            "lists: the GPU holds a chunk's, up to {}, with room for {} more",
            progress::human_bytes(largest),
            progress::human_bytes(plan::view_room(plan.view_capacity, largest))
        );
    }
}

/// Says how many edits of the run named a synapse that doesn't exist, if any did.
pub fn print_dropped(edits: u64) {
    if edits > 0 {
        println!("dropped {edits} edits to synapses that don't exist");
    }
}

/// What a run says when a Ctrl-C ends it at the end of a tick.
pub fn announce_stop(tick: u64) {
    eprintln!("Ctrl-C: the run ends with tick {tick}, and what it reached is written");
}
