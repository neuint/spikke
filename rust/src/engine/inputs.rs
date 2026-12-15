//! Signals from outside the network (`--input FILE`): a text file with one signal per line,
//! `TICK NODE CHANNEL AMOUNT`. `TICK` is the tick count of the network at which the node reads
//! the signal (a new file is at tick 0, so `0` is read in its first tick), `NODE` the node's
//! index in the whole network, `CHANNEL` the inbox value the amount is added to. Empty lines
//! and what follows a `#` are skipped.
//!
//! An input is never part of a file: the run adds it to the inbox just before the tick that
//! reads it, so a network stopped at any tick and run again with the same input file gets
//! every signal once.

use std::fs;
use std::ops::Range;
use std::path::Path;

use crate::domain::format::{INBOX_VALUE_BYTES, Shape};
use crate::engine::chunk_processor::Incoming;
use crate::platform::error;
use crate::platform::hash;

/// One signal from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Input {
    /// The tick count at which the node reads it.
    pub tick: u64,
    /// The receiver's index in the whole network.
    pub node: u64,
    /// The inbox value it is added to.
    pub channel: u32,
    /// What is added.
    pub amount: i32,
}

/// The signals of an input file, in the order of their ticks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inputs {
    signals: Vec<Input>,
}

impl Inputs {
    /// Reads the input file at `path` for a network of `nodes` nodes whose model has
    /// `channels` inbox values per node.
    pub fn load(path: &Path, nodes: u64, channels: u32) -> error::Result<Inputs> {
        let shown = path.display();
        let text = fs::read_to_string(path).map_err(|e| format!("reading {shown}: {e}"))?;
        Ok(Inputs::parse(&text, nodes, channels).map_err(|e| format!("{shown}: {e}"))?)
    }

    /// Parses the text of an input file; the error names the line.
    pub fn parse(text: &str, nodes: u64, channels: u32) -> Result<Inputs, String> {
        let mut signals: Vec<Input> = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let at = |reason: String| format!("line {}: {reason}", number + 1);
            let words: Vec<&str> = line.split_whitespace().collect();
            let [tick, node, channel, amount] = words.as_slice() else {
                return Err(at("a signal is TICK NODE CHANNEL AMOUNT".to_string()));
            };
            let input = Input {
                tick: tick.parse().map_err(|_| at(format!("TICK '{tick}'")))?,
                node: node.parse().map_err(|_| at(format!("NODE '{node}'")))?,
                channel: channel
                    .parse()
                    .map_err(|_| at(format!("CHANNEL '{channel}'")))?,
                amount: amount
                    .parse()
                    .map_err(|_| at(format!("AMOUNT '{amount}' (a 32-bit integer)")))?,
            };
            if input.node >= nodes {
                return Err(at(format!(
                    "node {} is not in a network of {nodes} nodes",
                    input.node
                )));
            }
            if input.channel >= channels {
                return Err(at(format!(
                    "channel {} is not one of the model's {channels}",
                    input.channel
                )));
            }
            signals.push(input);
        }
        signals.sort_unstable();
        Ok(Inputs { signals })
    }

    /// The signals read at tick count `tick`.
    #[must_use]
    pub fn at(&self, tick: u64) -> &[Input] {
        let first = self.signals.partition_point(|input| input.tick < tick);
        let end = self.signals.partition_point(|input| input.tick <= tick);
        &self.signals[first..end]
    }

    /// How many signals are read at the tick counts in `ticks`.
    #[must_use]
    pub fn count_in(&self, ticks: &Range<u64>) -> usize {
        let first = self
            .signals
            .partition_point(|input| input.tick < ticks.start);
        let end = self.signals.partition_point(|input| input.tick < ticks.end);
        end - first
    }

    /// The signals read at tick count `tick` by nodes of the file of `shape`, as
    /// `ChunkProcessor::deliver` takes them. Signals for nodes of other shards are left out.
    #[must_use]
    pub fn incoming(&self, tick: u64, shape: Shape) -> Vec<Incoming> {
        let own = shape.first_node..shape.first_node + shape.nodes;
        self.at(tick)
            .iter()
            .filter(|input| own.contains(&input.node))
            .map(|input| Incoming {
                // A file holds fewer than 2^32 nodes.
                node: (input.node - shape.first_node) as u32,
                channel: input.channel,
                amount: input.amount,
            })
            .collect()
    }

    /// Adds the signals read at tick count `tick` to `inboxes`, the inbox section of the file
    /// of `shape` as the host holds it, the way the GPU would: wrapping.
    pub fn add_to_inboxes(&self, tick: u64, shape: Shape, inboxes: &mut [u8]) {
        self.change_inboxes(tick, shape, inboxes, i32::wrapping_add);
    }

    /// Takes the signals read at tick count `tick` out of `inboxes` again: what a run that
    /// already added them writes to its file, which never holds an input.
    pub fn remove_from_inboxes(&self, tick: u64, shape: Shape, inboxes: &mut [u8]) {
        self.change_inboxes(tick, shape, inboxes, i32::wrapping_sub);
    }

    /// A SHA-256 of the signals, in hex: the same for two files that hold the same signals,
    /// whatever their lines' order and comments. Replicas of a run compare it.
    #[must_use]
    pub fn hash(&self) -> String {
        let mut bytes: Vec<u8> = Vec::with_capacity(self.signals.len() * 24);
        for input in &self.signals {
            bytes.extend_from_slice(&input.tick.to_le_bytes());
            bytes.extend_from_slice(&input.node.to_le_bytes());
            bytes.extend_from_slice(&input.channel.to_le_bytes());
            bytes.extend_from_slice(&input.amount.to_le_bytes());
        }
        hash::hex(&hash::sha256(&[b"spikke inputs 1", &bytes]))
    }

    fn change_inboxes(
        &self,
        tick: u64,
        shape: Shape,
        inboxes: &mut [u8],
        change: fn(i32, i32) -> i32,
    ) {
        for signal in self.incoming(tick, shape) {
            let value =
                u64::from(signal.node) * u64::from(shape.channels) + u64::from(signal.channel);
            let at = (value * INBOX_VALUE_BYTES) as usize;
            let bytes: &mut [u8; 4] = (&mut inboxes[at..at + 4])
                .try_into()
                .expect("an inbox value is 4 bytes");
            *bytes = change(i32::from_le_bytes(*bytes), signal.amount).to_le_bytes();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::format::{Dimensions, Shard};

    #[test]
    fn parses_sorts_and_finds_by_tick() {
        let text = "# tick node channel amount\n\n5 3 1 -7\n0 9 0 2  # first\n5 1 0 4\n";
        let inputs = Inputs::parse(text, 10, 2).expect("a valid file");
        assert_eq!(inputs.at(0).len(), 1);
        assert_eq!(inputs.at(1), &[]);
        let at_five: Vec<(u64, i32)> = inputs.at(5).iter().map(|i| (i.node, i.amount)).collect();
        assert_eq!(at_five, [(1, 4), (3, -7)]);
        assert_eq!(inputs.count_in(&(0..5)), 1);
        assert_eq!(inputs.count_in(&(0..6)), 3);
    }

    #[test]
    fn refuses_what_is_not_a_signal_of_this_network() {
        for (text, reason) in [
            ("1 2 3", "line 1: a signal is TICK NODE CHANNEL AMOUNT"),
            (
                "\n0 10 0 1",
                "line 2: node 10 is not in a network of 10 nodes",
            ),
            ("0 1 2 1", "channel 2 is not one of the model's 2"),
            ("0 1 0 1.5", "AMOUNT '1.5'"),
            ("-1 1 0 1", "TICK '-1'"),
        ] {
            let error = Inputs::parse(text, 10, 2).expect_err(text);
            assert!(error.contains(reason), "{text}: {error}");
        }
    }

    #[test]
    fn a_shard_takes_only_its_own_nodes() {
        let dimensions = Dimensions::try_new(&[10]).expect("a space");
        let shard = Shard::try_new(1, 2).expect("a shard");
        let shape = Shape::try_new_shard(dimensions, 1, shard, 0)
            .and_then(|shape| shape.with_model(2, 0))
            .expect("a shape");
        let inputs = Inputs::parse("3 4 0 1\n3 5 1 6\n3 5 1 -2\n3 9 0 8", 10, 2).expect("valid");
        let incoming = inputs.incoming(3, shape);
        let got: Vec<(u32, u32, i32)> = incoming
            .iter()
            .map(|signal| (signal.node, signal.channel, signal.amount))
            .collect();
        assert_eq!(got, [(0, 1, -2), (0, 1, 6), (4, 0, 8)]);
        let mut inboxes = vec![0u8; 5 * 2 * 4];
        inboxes[4..8].copy_from_slice(&i32::MAX.to_le_bytes());
        inputs.add_to_inboxes(3, shape, &mut inboxes);
        let value = |at: usize| i32::from_le_bytes(inboxes[at * 4..at * 4 + 4].try_into().unwrap());
        assert_eq!(value(1), i32::MAX.wrapping_add(4), "node 5, channel 1");
        assert_eq!(value(8), 8, "node 9, channel 0");
    }
}
