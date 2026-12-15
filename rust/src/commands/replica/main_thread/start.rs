//! The start of a run, when the replicas find where each other is, and the end, when a
//! finished replica stays for the others.

use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::commands::replica::hooks::{self, START_GRACE_MS};
use crate::commands::replica::main_thread::replica_run::ReplicaRun;
use crate::commands::replica::timing::{self, LINGER_FOR, START_GRACE};
use crate::domain::events;
use crate::domain::traffic::Kind;
use crate::platform::error;

impl ReplicaRun<'_> {
    /// Waits for the other replicas to tell where they are, until every shard has a quorum of
    /// replicas at the same tick, and sets the tick count the run ends at.
    pub fn start(&mut self, ticks: u64) -> error::Result<()> {
        let mine = self.processor.tick();
        let manifest = self.client.shared.manifest();
        let peers = self.client.peers_for(self.client.shared.own.shard);
        let mut reported = Instant::now();
        let started = Instant::now();
        let grace = hooks::hook(START_GRACE_MS)?.map_or(START_GRACE, Duration::from_millis);
        loop {
            if self.interrupt.is_set() {
                return Err(format!("interrupted: {} unchanged", self.path()).into());
            }
            self.check()?;
            self.keep_view()?;
            let mut absent: Vec<&str> = Vec::new();
            let mut present: Vec<(u32, u64)> = vec![(self.client.shared.own.shard, mine)];
            let mut running: Option<u64> = None;
            for peer in &peers {
                let Some(status) = self
                    .client
                    .ask(peer, Kind::Status, "/replica/status")
                    .and_then(|answer| serde_json::from_slice::<Value>(&answer.body).ok())
                else {
                    absent.push(peer);
                    continue;
                };
                if status["manifest"].as_str() != Some(&self.client.shared.manifest_hash()) {
                    return Err(format!(
                        "replica {peer} runs with a network file that describes another run \
                         (its network, its shards, its settings or its replicas differ): every \
                         replica of a run needs the same"
                    )
                    .into());
                }
                if status["inputs"].as_str() != self.client.shared.inputs.as_deref() {
                    // The others would wait for this replica: they are told why it won't come.
                    let reason = format!(
                        "replicas {peer} and {} run with other signals from outside: every \
                         replica of a run needs the same --input, or none",
                        self.client.shared.own.name
                    );
                    self.client.abort_all(&reason);
                    return Err(reason.into());
                }
                let (Some(shard), Some(tick)) = (status["shard"].as_u64(), status["tick"].as_u64())
                else {
                    continue;
                };
                present.push((shard as u32, tick));
                running = running.or(status["end"].as_u64());
            }
            let first = present.iter().map(|&(_, tick)| tick).max().unwrap_or(mine);
            let missing: Vec<String> = (0..manifest.shards())
                .filter(|&shard| {
                    let ready = present.iter().filter(|&&at| at == (shard, first)).count();
                    ready < manifest.quorum(shard)
                })
                .map(|shard| shard.to_string())
                .collect();
            let end = match running {
                Some(end) => Some(end),
                // A manifest that takes over a run under way starts none.
                None if missing.is_empty()
                    && manifest.from <= first
                    && (absent.is_empty() || started.elapsed() > grace) =>
                {
                    if !absent.is_empty() {
                        self.client.shared.tell(
                            events::Kind::Members,
                            &format!(
                                "starting without replica(s) {}: they join when they are up",
                                absent.join(", ")
                            ),
                        );
                    }
                    Some(first.checked_add(ticks).ok_or_else(|| {
                        format!("at tick {first}, {ticks} more don't fit the counter")
                    })?)
                }
                None => None,
            };
            if let Some(end) = end {
                if running.is_some() {
                    self.client.shared.tell(
                        events::Kind::Run,
                        &format!("joining a run that is under way, until tick {end}"),
                    );
                } else {
                    self.client.shared.tell(
                        events::Kind::Run,
                        &format!(
                            "every shard has its quorum at tick {first}: running until tick {end}"
                        ),
                    );
                }
                self.client.shared.state().end = Some(end);
                self.frontier = first;
                self.rejoining = first > mine;
                return Ok(());
            }
            if reported.elapsed() > Duration::from_secs(5) && !missing.is_empty() {
                eprintln!(
                    "waiting for a quorum of replicas at tick {first} of shard(s) {}",
                    missing.join(", ")
                );
                reported = Instant::now();
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    /// Stays for the replicas that haven't reached the tick this one finished at: they may
    /// still need its votes, its batches or its result.
    pub fn linger(&mut self) {
        self.set_phase("finished");
        self.shared().keep_history(self.file.path());
        let done = self.processor.tick();
        let peers = self.client.peers_for(self.shared().own.shard);
        let started = Instant::now();
        while started.elapsed() < timing::give_up_after() {
            // The monitor is shown the end of the run for as long as the replica is there.
            if let Err(err) = self.keep_view() {
                eprintln!("WARNING: no view for the monitor: {err}");
            }
            let mut waiting = false;
            let mut silent = false;
            for peer in &peers {
                let tick = self
                    .client
                    .ask(peer, Kind::Status, "/replica/status")
                    .and_then(|answer| serde_json::from_slice::<Value>(&answer.body).ok())
                    .and_then(|status| status["tick"].as_u64());
                match tick {
                    Some(tick) if tick < done => waiting = true,
                    Some(_) => {}
                    None => silent = true,
                }
            }
            // A replica that doesn't answer has finished, or never started.
            if !waiting && (!silent || started.elapsed() > LINGER_FOR) {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}
