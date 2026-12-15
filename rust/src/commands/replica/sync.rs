//! `spikke sync`: brings a shard file to where the running replicas of its shard are, without
//! computing.

use std::error::Error;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use crate::commands::replica::batch::{self, BatchRecords, EMPTY_BATCH};
use crate::commands::replica::client::Client;
use crate::commands::replica::options::{self, ReplicaOptions};
use crate::commands::replica::shared::Shared;
use crate::commands::replica::timing::{self, WAIT};
use crate::commands::replica::words;
use crate::domain::digest;
use crate::domain::edit::Edit;
use crate::domain::format::Status;
use crate::domain::plan;
use crate::domain::synapse_target::SynapseTargets;
use crate::domain::vote::Batch;
use crate::engine::barrier;
use crate::engine::graph_file::{GraphFile, Section};
use crate::engine::options::Options;
use crate::engine::sections::{self, IO_SLICE_BYTES};
use crate::platform::error;
use crate::platform::interrupt::Interrupt;
use crate::platform::link::Link;
use crate::platform::system;

/// `spikke sync NETWORK`: brings this machine's shard file to where the running replicas of
/// its shard are, without computing. Takes the result of their latest committed tick into the file, a piece at
/// a time (the shard needn't fit in RAM), reads the file back and compares it with the
/// committed votes, and the lists whole (unless the file's are the committed ones), checked
/// the same way; then adds what the other shards sent in that tick, checked the same way, and
/// makes the lists follow it. The file is unchanged until a replica holds a committed result,
/// and "being written" from then until it holds one whole.
pub fn sync(replica: &ReplicaOptions) -> error::Result<()> {
    let (manifest, own) = options::load(replica, &Options::default())?;
    let (path, identity, own) = (own.file, own.identity, own.replica);
    let (path, shown) = (path.as_path(), path.display());
    let mut file = GraphFile::open_for_repair(path)?;
    let shape = file.shape();
    options::check_shard(path, shape, &manifest, &own)?;
    let link = Link::try_new(&identity, manifest.peers_of(&own.name))?;
    let interrupt = Interrupt::install()?;
    let lists = own_lists(&file, &interrupt)?;
    let previous = options::previous_manifest(&replica.network, &manifest);
    let shared = Shared::new(manifest, previous, link, own, shape, file.tick());
    // A sync holds the lists it takes in RAM: no more than the RAM budget a run has by default.
    let lists_bound = plan::default_ram_budget(system::total_ram_bytes());
    let mut client = Client::new(&shared, lists_bound);
    println!(
        "{shown}: shard {} of network {:016x}, at tick {}; asking the replicas of its shard",
        shape.shard,
        shape.network,
        file.tick()
    );
    let started = Instant::now();
    await_a_result(&mut client, path, started, &interrupt)?;
    // From here on the records go from the link into the file, a piece at a time: the shard
    // is never held in memory, only its inboxes and digest words are. The file is "being
    // written" until it is found to hold a committed result.
    interrupt.note_existing_file(file.path());
    interrupt.start_overwrite(|| file.set_status(Status::Writing))?;
    let (tick, inboxes, mut targets) =
        take_result(&mut client, &mut file, lists, started, &interrupt)?;
    complete(&mut file, tick, &inboxes, &mut targets, &interrupt)?;
    println!(
        "done: {shown} is at tick {tick}, as {} replica(s) of its shard voted",
        shared.manifest().quorum(shared.own.shard)
    );
    Ok(())
}

/// The lists of `file`, when they are whole: those of the result taken needn't come if they are
/// the same. Damaged ones are taken whole: `None`.
fn own_lists(file: &GraphFile, interrupt: &Interrupt) -> error::Result<Option<SynapseTargets>> {
    match sections::read_targets(file, 0, interrupt) {
        Ok(Some(targets)) => Ok(Some(targets)),
        Ok(None) => Err(format!("interrupted: {} unchanged", file.path().display()).into()),
        Err(err) => {
            println!("{err}: they are taken whole");
            Ok(None)
        }
    }
}

/// Waits until a replica of the shard holds a committed result. Until then the file at `path`
/// is as it was.
fn await_a_result(
    client: &mut Client,
    path: &Path,
    started: Instant,
    interrupt: &Interrupt,
) -> error::Result<()> {
    let shown = path.display();
    while client.held_results(0)?.is_empty() {
        if interrupt.is_set() {
            return Err(format!("interrupted: {shown} unchanged").into());
        }
        if started.elapsed() > timing::give_up_after() {
            return Err(format!(
                "no replica of the shard gave a committed result; {shown} unchanged. A sync \
                 needs a run of the shard's replicas under way"
            )
            .into());
        }
        thread::sleep(WAIT);
    }
    Ok(())
}

/// Takes the result of the replicas' latest committed tick into `file`, which is "being
/// written", with its lists (unless `lists`, the file's own, are the committed ones) and what
/// every shard sent in that tick: the barrier of the tick. Tries again until a replica gives all
/// of it. Returns the tick count the file is then at, its inboxes and its lists.
fn take_result(
    client: &mut Client,
    file: &mut GraphFile,
    mut lists: Option<SynapseTargets>,
    started: Instant,
    interrupt: &Interrupt,
) -> error::Result<(u64, Vec<u8>, SynapseTargets)> {
    let shown = file.path().display().to_string();
    let left = |what: &str| left_being_written(&shown, what);
    let shape = file.shape();
    // The result the file holds whole after a try that then lacked a batch: the next try
    // takes only the blocks that differ from it.
    let mut held: Option<(Vec<u32>, Vec<u8>)> = None;
    loop {
        if interrupt.is_set() {
            return Err(left("interrupted"));
        }
        if started.elapsed() > timing::give_up_after() {
            return Err(left(
                "no replica of the shard gave the rest of a committed result",
            ));
        }
        let held_lists = lists.as_ref().map(|targets| {
            let words = digest::target_words(targets, shape.first_node);
            (words::words_hash(&words), targets.used_bytes())
        });
        let fetched = client.fetch_result_in_file(0, file, &mut held, held_lists);
        let Some(taken) = fetched.map_err(|err| left(&err.to_string()))? else {
            thread::sleep(WAIT);
            continue;
        };
        if let Some(targets) = taken.targets {
            lists = Some(targets);
        }
        let batches = committed_batches(client, taken.tick);
        let Some(batches) = batches.map_err(|err| left(&err.to_string()))? else {
            held = Some((taken.words, taken.inboxes));
            thread::sleep(WAIT);
            continue;
        };
        let mut inboxes = taken.inboxes;
        let mut targets = lists
            .take()
            .ok_or_else(|| left("no lists came with the result"))?;
        let ranges = client.shared.manifest().ranges().to_vec();
        take_batches_in_file(file, &shown, &batches, &ranges, &mut inboxes, &mut targets)?;
        return Ok((taken.tick + 1, inboxes, targets));
    }
}

/// The committed batches of a tick to this shard, each with the shard that sent it.
type Batches = Vec<(u32, Arc<Vec<u8>>)>;

/// What every shard sent this one in tick `tick`, each batch checked against its shard's commit
/// and with the shard that sent it: the signals of the others, and the edits of this shard's
/// synapses. All of them are taken before the file changes again, so that a try that lacks one
/// leaves the result whole: `None` then.
fn committed_batches(client: &mut Client, tick: u64) -> error::Result<Option<Batches>> {
    let own = client.shared.own.shard;
    let empty = Batch::of(&EMPTY_BATCH);
    let mut batches: Batches = Vec::new();
    for shard in 0..client.shared.manifest().shards() {
        if client.committed(shard, tick)?.is_none() {
            client.pull_votes(shard, tick, true);
        }
        let batch = match client.committed(shard, tick)? {
            Some(vote) if vote.components.batches[own as usize] == empty => continue,
            Some(vote) => client.fetch_batch(shard, tick, &vote),
            None => None,
        };
        let Some(batch) = batch else {
            return Ok(None);
        };
        batches.push((shard, batch));
    }
    Ok(Some(batches))
}

/// Makes `file` whole at `tick`: writes its inboxes, its lists and the tick count, and only
/// then the status.
fn complete(
    file: &mut GraphFile,
    tick: u64,
    inboxes: &[u8],
    targets: &mut SynapseTargets,
    interrupt: &Interrupt,
) -> error::Result<()> {
    let shown = file.path().display().to_string();
    let corrupted = |err: Box<dyn Error>| format!("{err}; {shown} is corrupted");
    // The file's own section may be damaged, or another layout of the same lists: written whole.
    targets.mark_changed();
    let mut write = || -> error::Result<()> {
        let mut at = 0u64;
        for slice in inboxes.chunks(IO_SLICE_BYTES) {
            file.write_at(Section::Inboxes, at, slice)?;
            at += slice.len() as u64;
        }
        sections::save_targets(file, targets)?;
        file.set_tick(tick)?;
        file.sync()
    };
    write().map_err(corrupted)?;
    interrupt
        .complete_file(|| file.set_status(Status::Complete))
        .map_err(corrupted)?;
    Ok(())
}

/// The error of a sync that went wrong, `what`, once it had begun to write the file `shown`:
/// what to do about the file.
fn left_being_written(shown: &str, what: &str) -> Box<dyn Error> {
    format!(
        "{what}; {shown} holds a part of a result and is marked \"being written\": run spikke \
         sync again when the shard's replicas are up"
    )
    .into()
}

/// Adds the signals of `batches`, the committed batches to the shard of `file` of the tick whose
/// result a sync took (each with the shard that sent it), to `inboxes`, applies their edits of
/// the shard's synapses to `file`, shown as `shown`, which the sync is writing, and makes
/// `targets`, the lists of that result, follow them: the barrier of the tick. An error says what
/// to do about the file.
fn take_batches_in_file(
    file: &mut GraphFile,
    shown: &str,
    batches: &[(u32, Arc<Vec<u8>>)],
    ranges: &[Range<u64>],
    inboxes: &mut [u8],
    targets: &mut SynapseTargets,
) -> error::Result<()> {
    let shape = file.shape();
    let mut edits: Vec<Edit> = Vec::new();
    let mut taken: Vec<(u32, BatchRecords)> = Vec::new();
    for (shard, batch) in batches {
        let mut records = batch::records_of(batch)
            .ok_or_else(|| left_being_written(shown, "a committed batch isn't whole records"))?;
        batch::add_to_inboxes(inboxes, shape.channels, &records.signals);
        edits.append(&mut records.edits);
        taken.push((*shard, records));
    }
    batch::edits_of_shard(edits, shape)
        .and_then(|edits| barrier::apply_edits_in_file(file, &edits))
        .map_err(|err| left_being_written(shown, &err.to_string()))?;
    let (changes, connects) = batch::list_changes(taken, shape, ranges)
        .map_err(|err| left_being_written(shown, &err.to_string()))?;
    targets.apply_barrier(&changes, &connects);
    Ok(())
}

#[cfg(test)]
mod tests;
