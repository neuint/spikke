//! The run once everything is in place: the ticks, the last write, and what it says at the
//! end.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::commands::replica::hooks::{
    self, BALANCE_WINDOW, DELAY_MS, FAULT_AT_TICK, LIE_FROM_TICK, TARGET_FAULT_AT_TICK,
};
use crate::commands::replica::main_thread::{Balance, Feeds, ReplicaRun};
use crate::domain::format::{NODE_BYTES, Shape};
use crate::engine::barrier;
use crate::engine::chunk_processor::OUTPUT_BYTES;
use crate::engine::inputs::Inputs;
use crate::engine::options::Options;
use crate::engine::recorder::Recorder;
use crate::engine::report;
use crate::platform::error;
use crate::platform::progress;
use crate::platform::size;

/// Reads the input file and creates the recordings `options` name, for the shard of `shape`.
pub(super) fn open_feeds(options: &Options, shape: Shape) -> error::Result<Feeds> {
    let inputs = match &options.input {
        Some(path) => {
            let total = shape.dimensions.node_count();
            let inputs = Inputs::load(path, total, shape.channels)?;
            println!(
                "input: the signals of {} ({})",
                path.display(),
                inputs.hash()
            );
            Some(inputs)
        }
        None => None,
    };
    let held = shape.first_node..shape.first_node + shape.nodes;
    let range = options.record_nodes.clone().unwrap_or(held.clone());
    if range.start < held.start || range.end > held.end {
        return Err(format!(
            "--record-nodes {}..{}: this replica holds nodes {}..{}",
            range.start, range.end, held.start, held.end
        )
        .into());
    }
    // The tick of the first frame is set when the run knows where it starts.
    let record = |path: Option<&PathBuf>, what: &str, record_bytes: u64| match path {
        Some(path) => {
            println!(
                "recording {what} {}..{} after every tick in {}",
                range.start,
                range.end,
                path.display()
            );
            Recorder::create(path, shape.network, range.clone(), 0, record_bytes).map(Some)
        }
        None => Ok(None),
    };
    Ok(Feeds {
        nodes: record(options.record.as_ref(), "nodes", NODE_BYTES)?,
        outputs: record(
            options.record_outputs.as_ref(),
            "the outputs of nodes",
            OUTPUT_BYTES,
        )?,
        inputs,
        recorded: None,
    })
}

pub(super) fn run_replica(
    run: &mut ReplicaRun<'_>,
    ticks: u64,
    first_tick: u64,
    start: Instant,
) -> error::Result<()> {
    run.delay = hooks::hook(DELAY_MS)?.map(Duration::from_millis);
    run.lie_from = hooks::hook(LIE_FROM_TICK)?;
    run.fault_at = hooks::hook(FAULT_AT_TICK)?;
    run.target_fault_at = hooks::hook(TARGET_FAULT_AT_TICK)?;
    if let Some(window) = hooks::hook(BALANCE_WINDOW)? {
        run.balance = Balance::new(size::to_usize(window));
    }
    let _ = run.low_disk;
    run.start(ticks)?;
    run.ticks()?;
    let last_tick = run.processor.tick();
    if run.written != last_tick {
        run.write_file()?;
    }
    if let Some(recorder) = run.feeds.nodes.take() {
        println!("recorded {} tick(s)", recorder.finish()?);
    }
    if let Some(recorder) = run.feeds.outputs.take() {
        println!("recorded the outputs of {} tick(s)", recorder.finish()?);
    }
    run.linger();
    let outgrown = run.outgrown.take();
    let state = run.shared().state();
    let stopped = match (state.stop_at, state.outgrew) {
        (Some(at), _) if Some(at) == state.end => String::new(),
        (Some(_), Some(shard)) => format!(" (stopped for the lists of shard {shard})"),
        (Some(_), None) => " (stopped by Ctrl-C on a replica)".to_string(),
        (None, _) => String::new(),
    };
    let outgrew = state.outgrew.filter(|_| !stopped.is_empty());
    let (received, sent) = state.traffic.totals();
    println!(
        "done: {} overwritten in {}: now at tick {last_tick}{stopped}, {} tick(s) from tick \
         {first_tick}, {} result(s) taken from other replicas{}, {} tick(s) computed from the \
         log, {} signals sent to other shards \
         and {} taken from them, {} sent and {} received over the link, {} question(s) asked \
         through other replicas and {} passed on for them, {} of those to a replica that \
         passed them on (GPU time {})",
        run.path(),
        progress::human_duration(start.elapsed()),
        last_tick - first_tick,
        state.taken,
        if state.taken > 0 {
            format!(
                " ({} of their {} over the link)",
                progress::human_bytes(state.taken_bytes),
                progress::human_bytes(state.taken_whole)
            )
        } else {
            String::new()
        },
        state.replayed,
        state.signals_out,
        state.signals_in,
        progress::human_bytes(sent.bytes),
        progress::human_bytes(received.bytes),
        state.through_relays,
        state.relayed,
        state.relayed_further,
        progress::human_duration(run.processor.gpu_time())
    );
    report::print_dropped(state.dropped_edits);
    drop(state);
    // What the last ticks show of the run's balance, once more where the run's summary is.
    run.balance_summary();
    // Lists that outgrew their room before the last tick asked for stopped every replica: the
    // replicas whose own lists outgrew it say so as a run of one file does (a stop that came from
    // another replica may have come first), the others name the shard.
    match (outgrown, run.outgrown_at, outgrew) {
        (Some(why), Some(at), _) => Err(barrier::outgrown(at, &why).into()),
        (Some(why), None, Some(_)) => Err(barrier::outgrown(last_tick, &why).into()),
        (None, _, Some(shard)) => Err(outgrown_elsewhere(shard, last_tick).into()),
        _ => Ok(()),
    }
}

/// The error of a replica that stopped with every other at `tick` because the lists of shard
/// `shard`, another than its own, grew past the room their runs planned for them.
#[must_use]
fn outgrown_elsewhere(shard: u32, tick: u64) -> String {
    format!(
        "the incoming lists (synapseTarget) of shard {shard} grew past the room its run planned for \
         them: every replica stopped at tick {tick}; run again to go on"
    )
}
