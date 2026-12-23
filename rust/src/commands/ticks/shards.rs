//! The command for the parts of a network run together: checks, the plans, loading.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::commands::ticks::finish_shards;
use crate::commands::ticks::part::{Loading, Part, Planned};
use crate::commands::ticks::tick_run::Feeds;
use crate::domain::edge_target::{EdgeTargets, ListSizes};
use crate::domain::format::Shape;
use crate::domain::manifest::LiveIo;
use crate::domain::model::Model;
use crate::domain::plan::{Asks, Budgets, KeptLists, Plan};
use crate::engine::graph_file::{self, GraphFile};
use crate::engine::options::Options;
use crate::engine::planning;
use crate::engine::report;
use crate::engine::sections;
use crate::engine::socket_io::SocketIo;
use crate::engine::watch::{self, Watch};
use crate::platform::error;
use crate::platform::gpu::Gpu;
use crate::platform::interrupt::Interrupt;

/// Runs `ticks` ticks of a network whose parts are the files `paths`, together: in every tick
/// each part runs, what the parts sent each other is delivered, and only then does the tick end,
/// so a signal reaches a node of another part in the same tick it would within one file. A
/// part that fits its share of the budgets is held in RAM: its file is read until every tick
/// has run, then overwritten. A part that doesn't stays in its file (the `file` tier) and is
/// changed by every tick, so it is marked "being written" from the first tick to the end.
pub fn run_shards(paths: &[PathBuf], ticks: u64, options: &Options) -> error::Result<()> {
    run_parts(paths, ticks, options, None)
}

/// Runs the parts `paths` as [`run_shards`] does, with the socket `live` names, if any: what
/// its clients send is added at the next tick that starts, and the outputs of every tick go to
/// them.
pub(super) fn run_parts(
    paths: &[PathBuf],
    ticks: u64,
    options: &Options,
    live: Option<&LiveIo>,
) -> error::Result<()> {
    let files = open_parts(paths)?;
    let shapes: Vec<Shape> = files.iter().map(|(_, file)| file.shape()).collect();
    let first_tick = files[0].1.tick();
    first_tick
        .checked_add(ticks)
        .ok_or_else(|| format!("at tick {first_tick}, {ticks} more don't fit the counter"))?;
    let model = planning::load_model_of(&files[0].0, shapes[0], options)?;

    let interrupt = Interrupt::install()?;
    let gpu = Gpu::try_new(options.adapter.as_deref())?;
    let planned = plan_from_lists(&files, &shapes, &model, &gpu, options, &interrupt)?;
    println!("Using {}", gpu.describe());
    report::print_model(shapes[0], options, first_tick);

    let start = Instant::now();
    let network = 0..shapes[0].dimensions.node_count();
    let mut feeds = Feeds::open(options, shapes[0], network, first_tick, ticks)?;
    if let Some(live) = live {
        let socket = SocketIo::open(live, shapes[0].network, shapes[0].channels, first_tick)?;
        socket.announce();
        feeds.socket = Some(socket);
    }
    let loading = Loading {
        gpu: &gpu,
        model: &model,
        feeds: &feeds,
        first_tick,
        ticks,
        options,
        interrupt: &interrupt,
    };
    let mut parts: Vec<Part> = Vec::new();
    let mut watches: Vec<Watch> = Vec::new();
    let PlannedParts { kept, lists, plans } = planned;
    let parts_to_run = files.into_iter().zip(lists).zip(plans).zip(&kept);
    for ((((path, file), targets), (plan, budgets)), kept) in parts_to_run {
        let planned = Planned {
            path,
            file,
            targets,
            plan,
            budgets,
            kept,
        };
        let (part, watch) = Part::load(planned, &loading)?;
        parts.push(part);
        watches.push(watch);
    }
    let watching: Vec<&Watch> = watches.iter().collect();
    watch::serving(&watching, || {
        finish_shards::finish_shards(ShardRun {
            parts,
            shapes: &shapes,
            watches: &watches,
            feeds,
            asked: ticks,
            delay: options.delay.unwrap_or_default(),
            first_tick,
            interrupt: &interrupt,
            start,
        })
    })
}

/// Opens the files `paths` for a run together, and returns them in shard order: all the parts
/// of one network, at the same tick, none named twice.
fn open_parts(paths: &[PathBuf]) -> error::Result<Vec<(PathBuf, GraphFile)>> {
    let mut files: Vec<(PathBuf, GraphFile)> = Vec::new();
    let mut seen: Vec<PathBuf> = Vec::new();
    for path in paths {
        // The same file under two names would be locked against itself.
        let real = fs::canonicalize(path).unwrap_or_else(|_| path.clone());
        if seen.contains(&real) {
            return Err(format!("{} is named twice", path.display()).into());
        }
        seen.push(real);
        // A damaged header is reported before a missing write permission.
        GraphFile::check_readable(path)?;
        files.push((path.clone(), GraphFile::open(path)?));
    }
    graph_file::check_parts(files)
}

/// What the parts of a run keep of their lists, the lists, and each part's plan with the budgets
/// it was made in, all in the order of the files.
struct PlannedParts {
    kept: Vec<KeptLists>,
    lists: Vec<EdgeTargets>,
    plans: Vec<(Plan, Budgets)>,
}

/// Reads the lists of every part and plans the parts from them: each part keeps its lists whole
/// in RAM, and the GPU holds the view of a chunk's. Sections past the RAM budget are refused by
/// their lengths, before any is read.
fn plan_from_lists(
    files: &[(PathBuf, GraphFile)],
    shapes: &[Shape],
    model: &Model,
    gpu: &Gpu,
    options: &Options,
    interrupt: &Interrupt,
) -> error::Result<PlannedParts> {
    let limits = gpu.plan_limits();
    let sections: Vec<u64> = files.iter().map(|(_, file)| file.targets_len()).collect();
    let kept = planning::kept_parts(shapes, Asks::from(model), &sections);
    planning::check_lists_fit_ram(&kept, &limits, options)?;
    let mut lists: Vec<EdgeTargets> = Vec::with_capacity(files.len());
    for ((_, file), kept) in files.iter().zip(&kept) {
        let Some(targets) = sections::read_targets(file, kept.bound(), interrupt)? else {
            return Err("interrupted: every file unchanged".into());
        };
        lists.push(targets);
    }
    let sizes: Vec<ListSizes> = lists.iter().map(ListSizes::from).collect();
    let plans = planning::plan_parts(shapes, Asks::from(model), &sizes, &limits, options)?;
    drop(sizes);
    Ok(PlannedParts { kept, lists, plans })
}

/// The parts of a network loaded for a run together, and what the run was asked.
pub(super) struct ShardRun<'run, 'gpu> {
    pub(super) parts: Vec<Part<'gpu>>,
    pub(super) shapes: &'run [Shape],
    /// The monitor's side of each part, in the order of `parts`.
    pub(super) watches: &'run [Watch],
    pub(super) feeds: Feeds,
    pub(super) asked: u64,
    /// How long the run waits before every tick (`--delay`).
    pub(super) delay: Duration,
    pub(super) first_tick: u64,
    pub(super) interrupt: &'run Interrupt,
    pub(super) start: Instant,
}
