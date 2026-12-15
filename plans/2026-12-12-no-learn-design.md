# Synapses without learn: design

Approved on 2026-12-12 from the walkthrough https://claude.ai/artifact/KGe8rEmDnfLxTmL4v4ivPh,
with the four recommendations at its end. It is implemented before the synapseTarget plan's
Tasks 2–8 (plans/2026-12-12-synapse-target.md), which build on it.

## The model API

```wgsl
// Unchanged: may change any of its 16 info bytes.
fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult

// Every synapse, every tick, fired or not, with what it had when the tick began. `neuron` is its
// neuron's new info; `output` its neuron's output in this tick.
fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult
struct SynapseResult { signal: Signal, info: SynapseInfo, destination: Position }

// Optional: up to CHANGES changes to any synapse of the network, k = 0 .. CHANGES - 1.
const CHANGES: u32 = 0u;   // a model declares it like CHANNELS; 0 or absent: no `change`
fn change(info: NeuronInfo, output: u32, context: NeuronContext, k: u32) -> SynapseChange
struct SynapseChange {
    wanted: bool,
    source: Position,      // the neuron the synapse belongs to
    index: u32,            // which of its synapses
    setInfo: bool, info: SynapseInfo,
    setDestination: bool, destination: Position,
}
```

- `learn`, `learning.wesl`, `LEARNING`, `LEARNS`, `Model::learns` and every branch on "the model
  learns" go.
- Version bytes stay the user's: only `create` and set-up files write them. `EDGES` synapses per
  neuron stay, stored with their source.

## The order rule

1. A synapse sends with the info, and to the destination, it had when the tick began.
2. Its own `synapse` result is written first, in the tick, into the words its invocation owns.
   A destination outside the space is brought back into it (`% dimensions`), as in `create`.
3. Then come the edits from neurons, sorted by synapse (its source's index in the space, then its
   index), then by the neuron that asked (its index in the space, then `k`). Each edit sets only the
   fields it marks, and later ones win.
4. A synapse whose destination changed makes one move: from where it led when the tick began to
   where it ends up. It leaves the old target's synapseTarget list and goes onto the end of the new
   one's (this needs the synapseTarget section, so it comes with that plan).
5. Everything is read from tick t + 1.

Edits are never written by the GPU into words that other invocations own. A tick writes them to an
edit outbox, and the host applies them at the barrier. Edits to synapses stored in another shard
travel there like signals, in the batches. An edit naming a synapse that doesn't exist (index
≥ `EDGES`, or a source outside the space) is dropped and counted in the run's summary.

## Only what changed is written

- A synapse whose new info and destination equal the old ones writes nothing. One that changed
  writes its record and adds its number (record index in the chunk) to a changed list, through an
  atomic counter.
- The host reads the list, then copies back only the records it names into its edges in RAM. The
  list's order doesn't matter, because each entry names a different record.
- An edit applied at the barrier marks its synapse the same way.
- The host keeps a bitmap of the edges changed since the file was last written, one bit per
  synapse. A file write (end of a run, a checkpoint, a replica's barrier, or every tick in the
  `file` tier) writes only those records, coalescing adjacent ones.
- A tick that changes nothing writes no edges. Uploads are as today: in the `ram` and `file` tiers
  every chunk's edges go to the GPU every tick.

## Checks and votes

- The digest's edge words are always computed, by the GPU in every tick over every synapse (they
  are no longer zeros for any model). `Components.edges` is always a real hash.
- Replica snapshots, results taken from others and the monitor's view always carry the edges.
- Batches carry edit records after signals (and, with the synapseTarget plan, connects and moves).
  The batch hashes are in the votes, and the log keeps them for replaying.

## Decided with the approval

1. A synapseTarget entry stores the synapse's index: `2·D + 4 + 8` bytes (u32 index after the
   coordinates).
2. `CHANGES` is fixed per model, like `CHANNELS`.
3. Synapses added by `connect` exist only in a list, with no record, so nothing changes or moves
   them. Their entries hold index `NO_INDEX` = `0xFFFFFFFF`.
4. An edit to a synapse that doesn't exist is dropped and counted.
