// The resources of the entry points, declared once and imported by every module that uses them.
// The host binds each buffer to its `@binding` number (see `Gpu::dispatch`); an entry point's
// pipeline only has the ones it uses.

import package::core::constants::DIMENSIONS_COUNT;
import package::core::structs::Params;

// The chunk's neuron records, `NEURON_SIZE` bytes each, packed into words.
@group(0) @binding(0) var<storage, read_write> nodes: array<u32>;
// The chunk's synapse records, `edgesPerNode` per neuron of `getSynapseSize()` bytes each.
@group(0) @binding(1) var<storage, read_write> edges: array<u32>;
@group(0) @binding(2) var<uniform> params: Params;
// Size of each dimension of the space. Neuron `i` of the graph is at the position whose
// coordinates are the digits of `i` in mixed radix, dimension 0 the least significant.
@group(0) @binding(3) var<storage, read> dimensions: array<u32, DIMENSIONS_COUNT>;
// Position of the chunk's first neuron.
@group(0) @binding(4) var<storage, read> firstPosition: array<u32, DIMENSIONS_COUNT>;
// What every neuron of the file was sent in the last tick: `CHANNELS` values per neuron, in the
// file's neuron order (not the chunk's). Read by `tick`.
@group(0) @binding(5) var<storage, read> inbox: array<i32>;
// What the neurons are sent in this tick, laid out like `inbox`; the host swaps the two after
// every tick. Synapses of different invocations lead to the same neuron, so it is added to
// atomically.
@group(0) @binding(6) var<storage, read_write> nextInbox: array<atomic<i32>>;
// Positions of the first and the last neuron of the file: `DIMENSIONS_COUNT` coordinates each.
@group(0) @binding(7) var<storage, read> shardBounds: array<u32, 2u * DIMENSIONS_COUNT>;
// Signals to neurons of other shards, for the host to pass on: word 0 counts them, then
// `OUTBOX_RECORD_SIZE` words each. Invocations take a record by adding to the count, so the
// order of the records is not defined; the host sorts them.
@group(0) @binding(8) var<storage, read_write> outbox: array<atomic<u32>>;
// Signals from neurons of other shards, `INCOMING_RECORD_SIZE` words each, which `deliver` adds
// to `nextInbox`.
@group(0) @binding(9) var<storage, read> incoming: array<u32>;
// What the tick made of the file, as sums that don't depend on the order of chunks or
// invocations: `DIGEST_WORDS` words for each block of `DIGEST_BLOCK_SIZE` neurons, first the
// blocks of the neuron records (added by `tick`), then the blocks of what the file's own
// synapses sent (added by `seal`), then the blocks of the synapse records as the tick left them
// (added by `tick`). Replicas of a shard compare them (see `src/domain/digest.rs`).
@group(0) @binding(10) var<storage, read_write> digest: array<atomic<u32>>;
// What `neuron` returned as the output of each neuron of the chunk in this tick, one word per
// neuron. Nothing in a tick reads it: the host does, for a recording or the monitor.
@group(0) @binding(11) var<storage, read_write> outputs: array<u32>;
// Word 0 counts the neurons the last `tick` dispatch ran: the host sets it to 0 before and
// compares it with the chunk's neuron count after, so a dispatch that skipped some is an error.
@group(0) @binding(12) var<storage, read_write> ran: array<atomic<u32>>;
// The synapses the last `tick` dispatch wrote, because their info or destination changed: word 0
// counts them, then the chunk-local index of each. Invocations take an entry by adding to the
// count, so the order is not defined; each entry names a different synapse. The host sets the
// count to 0 before a tick, and has room for every synapse of the chunk.
@group(0) @binding(13) var<storage, read_write> changed: array<atomic<u32>>;
// A staging buffer for the records of the synapses `changed` lists, of at most 16 MiB: each
// `gather` dispatch copies a batch of them here, entry `params.changedFirst + k` from word
// `k · ceil(getSynapseSize() / 4)` on, and the host reads the batch back before the next.
@group(0) @binding(14) var<storage, read_write> packed: array<u32>;
// Edits of synapses the neurons of the last `tick` dispatch asked for (see `SynapseChange`), for
// the host to apply at the end of the tick: word 0 counts them, then `EDIT_RECORD_SIZE` words
// each. Invocations take a record by adding to the count, so the order is not defined; the host
// sorts them. It has room for `params.editCapacity`, at least one.
@group(0) @binding(15) var<storage, read_write> edits: array<atomic<u32>>;
// The view of the chunk's lists: the layout of the file's `synapseTarget` section (see
// `constants.wesl`) made by the host for the chunk's neurons alone, with no hole (`view` in
// `src/domain/synapse_target`), so a list is at most 4 GiB away. For each neuron of the chunk,
// the list of the synapses that lead to it. Read by `tick`, which gives a neuron the byte of its
// list's first entry (`NeuronContext.firstIncoming`); the GPU never writes it.
@group(0) @binding(16) var<storage, read> synapseTarget: array<u32>;
// Synapses the neurons of the last `tick` dispatch asked to add (see `Connection`), for the host
// to add to the lists at the end of the tick: word 0 counts them, then `CONNECT_RECORD_SIZE`
// words each, the destination's coordinates and then the index in the file of the neuron that
// asked. Invocations take a record by adding to the count, so the order is not defined; the host
// sorts them. It has room for `params.connectCapacity`, at least one.
@group(0) @binding(17) var<storage, read_write> connects: array<atomic<u32>>;
// Where the synapses of the neurons of one `destinations` dispatch lead: `DIMENSIONS_COUNT`
// coordinates for each, by neuron and then by synapse. The host builds the `synapseTarget`
// section of a new file from it. (Not `destinations`: that is the entry point's name.)
@group(0) @binding(18) var<storage, read_write> destinationWords: array<u32>;
