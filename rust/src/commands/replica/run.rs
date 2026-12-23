//! `spikke run NETWORK`: checks, the plan, the records, the threads that answer, then the run
//! on the main thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, Scope};
use std::time::Instant;

use crate::commands::replica::client::{self, Client};
use crate::commands::replica::main_thread::{ReplicaRun, VoteQueues};
use crate::commands::replica::options::{self, ReplicaOptions};
use crate::commands::replica::prepare;
use crate::commands::replica::run_replica;
use crate::commands::replica::server;
use crate::commands::replica::shared::{About, Shared};
use crate::engine::graph_file::GraphFile;
use crate::engine::inputs::Inputs;
use crate::engine::live::Listener;
use crate::engine::network_file::OwnReplica;
use crate::engine::options::Options;
use crate::engine::planning;
use crate::platform::error;
use crate::platform::gpu::Gpu;
use crate::platform::interrupt::Interrupt;

/// Runs `ticks` ticks of this machine's shard as one replica of the run the network file of
/// `replica` describes; `flags` are what the command line gives the run.
pub fn run(ticks: u64, flags: &Options, replica: &ReplicaOptions) -> error::Result<()> {
    let (manifest, own) = options::load(replica, flags)?;
    let OwnReplica {
        replica: own,
        identity,
        file: path,
        listen,
        options,
    } = own;
    let (path, options) = (path.as_path(), &options);
    let shape = GraphFile::check_readable(path)?;
    let file = GraphFile::open(path)?;
    options::check_shard(path, shape, &manifest, &own)?;
    let model = planning::load_model_of(path, shape, options)?;
    let first_tick = file.tick();

    let interrupt = Interrupt::install()?;
    interrupt.note_existing_file(path);
    let gpu = Gpu::try_new(options.adapter.as_deref())?;
    let planned = prepare::plan_from_lists(&file, &gpu, &model, &manifest, options, &interrupt)?;
    let (socket, link) = prepare::listen(listen.as_deref(), &manifest, &identity, &own)?;
    let loaded = prepare::load(file, planned, &gpu, &model, options, &interrupt)?;
    prepare::warn_of_overwrite(path, &manifest, &loaded);

    let about = About {
        tier: loaded.plan.tier.to_string(),
        adapter: gpu.describe(),
    };
    // The monitor's view is a convenience: a run goes on without it.
    let live = match Listener::open(path) {
        Ok(live) => Some(live),
        Err(err) => {
            eprintln!("WARNING: the monitor can't show this replica while it runs: {err}");
            None
        }
    };
    let previous = options::previous_manifest(&replica.network, &manifest);
    let mut shared = Shared::new(manifest, previous, link, own, shape, first_tick);
    shared.inputs = loaded.feeds.inputs.as_ref().map(Inputs::hash);
    shared.restore_history(path);
    let stop = AtomicBool::new(false);
    let open = Mutex::new(0usize);
    let start = Instant::now();
    thread::scope(|scope| {
        let (shared, stop) = (&shared, &stop);
        scope.spawn(|| server::accept(scope, &socket, shared, stop, &open));
        if let Some(live) = &live {
            let about = &about;
            scope.spawn(move || live.serve(stop, |request| shared.live(request, about)));
        }
        let votes = vote_queues(scope, shared);
        let client = Client::new(shared, loaded.lists_bound);
        let manifest_path = &replica.network;
        let mut run = ReplicaRun::new(client, loaded, votes, manifest_path, &identity, &interrupt);
        run.pace = options.delay.unwrap_or_default();
        let outcome = run_replica::run_replica(&mut run, ticks, first_tick, start);
        // Closes the vote queues, which ends their threads, and the listener.
        drop(run);
        stop.store(true, Ordering::SeqCst);
        outcome
    })
}

/// Starts a thread per other replica that sends it this replica's votes, and the thread that
/// starts one for each replica a new manifest adds, when it takes over. Returns their queues.
fn vote_queues<'scope>(scope: &'scope Scope<'scope, '_>, shared: &'scope Shared) -> VoteQueues {
    let (pushers, new_peers) = mpsc::channel::<(String, Receiver<Arc<Vec<u8>>>)>();
    scope.spawn(move || {
        for (peer, queue) in new_peers {
            scope.spawn(move || client::push_votes(&peer, &queue, shared));
        }
    });
    let mut senders: Vec<(String, Sender<Arc<Vec<u8>>>)> = Vec::new();
    for peer in shared.manifest().peers_of(&shared.own.name) {
        let (sender, queue) = mpsc::channel::<Arc<Vec<u8>>>();
        // The thread that starts them lives as long as `pushers`, which the run holds.
        let _ = pushers.send((peer.name.clone(), queue));
        senders.push((peer.name, sender));
    }
    VoteQueues { senders, pushers }
}
