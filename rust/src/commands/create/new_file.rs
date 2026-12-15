//! The command: checks, the plan, the lists, then the records, in RAM or straight into the
//! file.

use std::fs;
use std::path::Path;
use std::time::Instant;

use crate::commands::create::fill;
use crate::commands::create::lists;
use crate::domain::format::{Shape, Shard};
use crate::domain::model::Model;
use crate::domain::plan::{self, Asks, Budgets, Tier};
use crate::domain::synapse_target::{self, ListSizes};
use crate::engine::chunk_processor::ChunkProcessor;
use crate::engine::options::Options;
use crate::engine::planning::{self, Setup};
use crate::platform::error;
use crate::platform::gpu::{Gpu, GpuLimits};
use crate::platform::interrupt::Interrupt;
use crate::platform::progress;

/// Creates `out` with the given shape, every node and edge as the model makes them (spec "Run
/// flow" 1 and 2).
pub fn create(shape: Shape, out: &Path, options: &Options) -> error::Result<()> {
    create_next(shape, out, options, &mut None)
}

/// [`create`] for one of several files a process creates: `interrupt` is the Ctrl-C handler of
/// the process, installed by the first of them (only one can be) when its plan is printed.
pub(super) fn create_next(
    shape: Shape,
    out: &Path,
    options: &Options,
    interrupt: &mut Option<Interrupt>,
) -> error::Result<()> {
    check_new_path(out)?;
    let model = Model::load_with_setups(options.model.as_deref(), &options.setups)?;
    let shape = shape
        .with_model(model.channels, model.hash)?
        .with_setup(model.setup);
    let section = section_to_plan_for(shape);
    let gpu = Gpu::try_new(options.adapter.as_deref())?;
    let setup = Setup::try_new(
        gpu,
        shape,
        model,
        &ListSizes::section_only(section),
        &plan::Barrier::NONE,
        options,
    )?;
    let asks = Asks::from(&setup.model);
    let limits = setup.gpu.plan_limits();
    let room =
        setup
            .budgets
            .ram_bytes
            .saturating_sub(plan::chunks_ram(shape, asks, &limits, &setup.plan));

    // The file is at least its fixed sections and the heads of its lists: checked before any
    // GPU work, and again once the lists are known.
    planning::check_free_disk(
        out,
        shape.fixed_len() + synapse_target::heads_bytes(shape.nodes),
    )?;

    setup.print(out, shape, options, 0);

    let interrupt: &Interrupt = match interrupt {
        Some(installed) => installed,
        None => interrupt.insert(Interrupt::install()?),
    };
    let start = Instant::now();
    let plan = &setup.plan;
    let mut processor = ChunkProcessor::try_new(
        &setup.gpu,
        shape,
        plan.chunk_nodes,
        plan.view_capacity,
        &setup.model,
        0,
    )?;
    let Some(targets) = lists::build_targets(&mut processor, shape, plan, room, interrupt)? else {
        return Err("interrupted: nothing was written".into());
    };
    planning::check_free_disk(out, shape.fixed_len() + targets.used_bytes())?;
    warn_if_no_run_fits(
        out,
        shape,
        asks,
        &limits,
        &setup.budgets,
        targets.used_bytes(),
    );
    match plan.tier {
        Tier::Gpu | Tier::Ram => {
            fill::create_from_ram(&mut processor, shape, plan, &targets, out, interrupt)?;
        }
        Tier::File => fill::create_in_file(&mut processor, shape, plan, &targets, out, interrupt)?,
    }
    println!(
        "done: {} written in {}, all {} nodes created (GPU time {})",
        out.display(),
        progress::human_duration(start.elapsed()),
        shape.nodes,
        progress::human_duration(processor.gpu_time())
    );
    Ok(())
}

/// Refuses a path that exists, or whose folder doesn't.
pub(super) fn check_new_path(out: &Path) -> error::Result<()> {
    let shown = out.display();
    if fs::symlink_metadata(out).is_ok() {
        return Err(format!(
            "{shown} exists; pass it alone to process it in place, or choose another name"
        )
        .into());
    }
    let folder = match out.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    if !folder.is_dir() {
        return Err(format!("{shown}: folder {} doesn't exist", folder.display()).into());
    }
    Ok(())
}

/// The bytes of the lists the chunks of a new file of `shape` are planned beside. No lists are
/// read: the section is built in RAM, from the GPU's chunks, and the chunks get what it leaves
/// of the RAM budget. A whole network's is known before any GPU work (every synapse leads into
/// the file); a part's is planned at its share of the network's, and checked as it grows against
/// what the chunks leave.
fn section_to_plan_for(shape: Shape) -> u64 {
    if planning::chunk_budgets() && shape.shard != Shard::WHOLE {
        // The budgets are those of the chunks: the lists get the most a part's may take on top,
        // every synapse of the network leading into it.
        let network = shape
            .dimensions
            .node_count()
            .saturating_mul(shape.edges_per_node);
        return synapse_target::heads_bytes(shape.nodes)
            .saturating_add(network.saturating_mul(synapse_target::entry_bytes(shape.dimensions)));
    }
    synapse_target::new_section_bytes(shape)
}

/// Warns when a run of the new file `out` of `shape`, run by a model that asks for `asks`, would
/// keep more for its lists of `section` bytes (`plan::list_reserve`) than the RAM budget of
/// `budgets` the file was created in: no run in that budget can open it.
fn warn_if_no_run_fits(
    out: &Path,
    shape: Shape,
    asks: Asks,
    limits: &GpuLimits,
    budgets: &Budgets,
    section: u64,
) {
    let barrier = plan::Barrier::of_file(shape, asks);
    let reserve = plan::list_reserve(section, shape, &barrier, limits);
    if reserve > budgets.ram_bytes {
        println!(
            "WARNING: a run of {} keeps {} for its incoming lists (synapseTarget), more than the \
             RAM budget of {}: run it with a larger --ram-budget, or create the network in shards \
             with --shard",
            out.display(),
            progress::human_bytes(reserve),
            progress::human_bytes(budgets.ram_bytes)
        );
    }
}

/// Runs `body`; if it fails, deletes the incomplete file at `path` before returning the error.
pub(super) fn remove_on_error(
    path: &Path,
    body: impl FnOnce() -> error::Result<()>,
) -> error::Result<()> {
    let Err(err) = body() else {
        return Ok(());
    };
    match fs::remove_file(path) {
        Ok(()) => Err(err),
        Err(remove_err) => Err(format!(
            "{err}; removing the incomplete {} also failed: {remove_err}",
            path.display()
        )
        .into()),
    }
}
