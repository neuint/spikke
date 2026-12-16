//! What a run's socket and its clients say to each other, as text: JSON, one message a frame.
//!
//! The run sends `{"type":"hello",…}` when a client connects (the network, its tick count, the
//! model's channels and the `inputs` and `outputs` neurons as `[first, end]` runs), then
//! `{"type":"outputs","tick":T,"outputs":[…]}` after every tick it keeps up with: the outputs
//! of the `outputs` neurons in the order the network file names them, `T` the network's tick
//! count after the tick that gave them. A client sends `{"signals":[[neuron, channel, amount],
//! …]}`; a message the run can't take is dropped whole and answered
//! `{"type":"error","error":"…"}`.

use serde_json::{Value, json};

use crate::domain::manifest::LiveIo;
use crate::domain::node_set::NodeSet;

/// Bytes of an output.
const OUTPUT_BYTES: usize = 4;

/// A signal a client sent: added to what `node` reads on `channel` in the next tick that starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveSignal {
    /// The receiver's index in the whole network.
    pub node: u64,
    /// The inbox value it is added to.
    pub channel: u32,
    /// What is added.
    pub amount: i32,
}

/// The message a client gets when it connects, for a network `network` at tick count `tick`
/// whose model has `channels` inbox values.
#[must_use]
pub fn hello(network: u64, tick: u64, channels: u32, live: &LiveIo) -> String {
    let runs = |set: &NodeSet| -> Vec<[u64; 2]> {
        set.ranges()
            .iter()
            .map(|range| [range.start, range.end])
            .collect()
    };
    json!({
        "type": "hello",
        "network": format!("{network:016x}"),
        "tick": tick,
        "channels": channels,
        "inputs": runs(&live.inputs),
        "outputs": runs(&live.outputs),
    })
    .to_string()
}

/// The answer to a message the run can't take.
#[must_use]
pub fn error_reply(reason: &str) -> String {
    json!({ "type": "error", "error": reason }).to_string()
}

/// The signals of a client's message, all of them to neurons of `inputs` on one of `channels`
/// channels; otherwise why the message is refused.
pub fn parse_signals(
    text: &str,
    inputs: &NodeSet,
    channels: u32,
) -> Result<Vec<LiveSignal>, String> {
    if inputs.is_empty() {
        return Err("this run takes no signals: its network file names no inputs".to_string());
    }
    let message: Value = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
    let shape = "a message is {\"signals\": [[neuron, channel, amount], …]}";
    let Some(listed) = message.get("signals").and_then(Value::as_array) else {
        return Err(shape.to_string());
    };
    let mut signals: Vec<LiveSignal> = Vec::with_capacity(listed.len());
    for (at, item) in listed.iter().enumerate() {
        let numbers = item.as_array().filter(|numbers| numbers.len() == 3);
        let Some([node, channel, amount]) = numbers.map(Vec::as_slice) else {
            return Err(format!("signal {at}: {shape}"));
        };
        let node = node
            .as_u64()
            .ok_or(format!("signal {at}: a neuron is an index"))?;
        if !inputs.contains(node) {
            return Err(format!(
                "signal {at}: neuron {node} is not one of the inputs"
            ));
        }
        let channel = channel
            .as_u64()
            .filter(|channel| *channel < u64::from(channels))
            .ok_or(format!(
                "signal {at}: the model's channels are 0 to {}",
                channels - 1
            ))?;
        let amount = amount
            .as_i64()
            .and_then(|amount| i32::try_from(amount).ok())
            .ok_or(format!("signal {at}: an amount is a 32-bit integer"))?;
        signals.push(LiveSignal {
            node,
            channel: channel as u32,
            amount,
        });
    }
    Ok(signals)
}

/// The outputs of the `outputs` neurons in one tick, gathered from the parts of a network.
#[derive(Clone, Debug)]
pub struct OutputFrame {
    outputs: NodeSet,
    words: Vec<u32>,
}

impl OutputFrame {
    /// A frame of the neurons of `outputs`, all 0 until filled.
    #[must_use]
    pub fn new(outputs: &NodeSet) -> OutputFrame {
        OutputFrame {
            outputs: outputs.clone(),
            words: vec![0; outputs.len() as usize],
        }
    }

    /// How many outputs the frame holds.
    #[must_use]
    pub fn len(&self) -> u64 {
        self.words.len() as u64
    }

    /// Whether the frame holds no output.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Takes the outputs of the `outputs` neurons among those of `bytes`: the outputs of
    /// consecutive nodes from `first_node`, 4 bytes each, little-endian.
    pub fn fill(&mut self, first_node: u64, bytes: &[u8]) {
        let held = first_node..first_node + (bytes.len() / OUTPUT_BYTES) as u64;
        let mut at = 0usize;
        for range in self.outputs.ranges() {
            let start = range.start.max(held.start);
            let end = range.end.min(held.end);
            for node in start..end {
                let byte = (node - first_node) as usize * OUTPUT_BYTES;
                let word: [u8; OUTPUT_BYTES] = bytes[byte..byte + OUTPUT_BYTES]
                    .try_into()
                    .expect("a slice of 4 bytes");
                self.words[at + (node - range.start) as usize] = u32::from_le_bytes(word);
            }
            at += (range.end - range.start) as usize;
        }
    }

    /// The frame as the message the clients get, after the tick that left tick count `tick`.
    #[must_use]
    pub fn to_text(&self, tick: u64) -> String {
        json!({ "type": "outputs", "tick": tick, "outputs": self.words }).to_string()
    }
}

#[cfg(test)]
mod tests;
