//! The WebSocket of a run of one process (the network file's `inputs`, `outputs` and
//! `socket`): signals clients sent, added at the next tick that starts, and the outputs of the
//! `outputs` neurons, sent after every tick. Nothing waits for a client: a signal that comes
//! after the last tick began is lost, and a client that is slow misses outputs. A signal is
//! never written to a file.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::domain::format::Shape;
use crate::domain::manifest::LiveIo;
use crate::domain::socket_messages::{self, LiveSignal, OutputFrame};
use crate::engine::chunk_processor::Incoming;
use crate::platform::error;
use crate::platform::websocket::{Greeting, Hub, Parse};

/// The socket of a run, and the outputs of the tick under way.
pub struct SocketIo {
    hub: Hub<LiveSignal>,
    /// The network's tick count, for the greeting of a client that connects.
    tick: Arc<AtomicU64>,
    /// The outputs of the tick under way; `None` when the file names no `outputs`.
    frame: Option<OutputFrame>,
    inputs: u64,
}

impl SocketIo {
    /// Opens the socket `live` names for the network `network`, whose model has `channels`
    /// inbox values, at tick count `tick`.
    pub fn open(live: &LiveIo, network: u64, channels: u32, tick: u64) -> error::Result<SocketIo> {
        let count = Arc::new(AtomicU64::new(tick));
        let greeting: Greeting = {
            let (live, count) = (live.clone(), Arc::clone(&count));
            Box::new(move || {
                let tick = count.load(Ordering::Relaxed);
                socket_messages::hello(network, tick, channels, &live)
            })
        };
        let parse: Parse<LiveSignal> = {
            let inputs = live.inputs.clone();
            Box::new(move |text: &str| {
                socket_messages::parse_signals(text, &inputs, channels)
                    .map_err(|reason| socket_messages::error_reply(&reason))
            })
        };
        Ok(SocketIo {
            hub: Hub::listen(live.socket, greeting, parse)?,
            tick: count,
            frame: Some(OutputFrame::new(&live.outputs)).filter(|frame| !frame.is_empty()),
            inputs: live.inputs.len(),
        })
    }

    /// Where the socket listens.
    #[must_use]
    pub fn address(&self) -> SocketAddr {
        self.hub.address()
    }

    /// Says where the socket listens and what goes through it.
    pub fn announce(&self) {
        let outputs = self.frame.as_ref().map_or(0, OutputFrame::len);
        println!(
            "socket: ws://{} ({} input neuron(s), {outputs} output neuron(s))",
            self.address(),
            self.inputs
        );
    }

    /// Whether the run must read the outputs of its nodes back after every tick.
    #[must_use]
    pub fn wants_outputs(&self) -> bool {
        self.frame.is_some()
    }

    /// Takes the outputs of the `outputs` neurons among `bytes`, the outputs of consecutive
    /// nodes of the network from `first_node` in the tick under way.
    pub fn outputs(&mut self, first_node: u64, bytes: &[u8]) {
        if let Some(frame) = &mut self.frame {
            frame.fill(first_node, bytes);
        }
    }

    /// Sends the outputs of the tick that just ended, which left the tick count `tick`.
    pub fn end_tick(&mut self, tick: u64) {
        self.tick.store(tick, Ordering::Relaxed);
        if let Some(frame) = &self.frame {
            self.hub.send(frame.to_text(tick));
        }
    }

    /// The signals clients sent since the last call: those for the next tick.
    #[must_use]
    pub fn take(&self) -> Vec<LiveSignal> {
        self.hub.take()
    }

    /// The signals of `signals` for nodes of the file of `shape`, as
    /// `ChunkProcessor::deliver` takes them.
    #[must_use]
    pub fn incoming(signals: &[LiveSignal], shape: Shape) -> Vec<Incoming> {
        let own = shape.first_node..shape.first_node + shape.nodes;
        signals
            .iter()
            .filter(|signal| own.contains(&signal.node))
            .map(|signal| Incoming {
                // A file holds fewer than 2^32 nodes.
                node: (signal.node - shape.first_node) as u32,
                channel: signal.channel,
                amount: signal.amount,
            })
            .collect()
    }
}
