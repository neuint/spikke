import { NODE_BYTES } from './space';

// Tier and chunk planning, as rust/src/domain/plan/ does it.

export type Tier = 'gpu' | 'ram' | 'file';

export type PlanInput = {
  nodes: bigint;
  edges: bigint;
  /** Bytes of one synapse record. */
  edge: bigint;
  /** Dimensions the space uses, D: an edit record holds two positions of D coordinates. */
  dimensions: number;
  /** Edits of synapses a neuron may ask for in a tick: the model's `CHANGES`, 0 without one. */
  changes?: bigint;
  /** Whether a neuron may ask to add a synapse in a tick: the model declares `connect`. */
  connects?: boolean;
  /** The file's incoming lists (`listSizes`, `uniformLists`): the synapseTarget section is kept
   * whole in RAM for the whole run, and the GPU holds the lists of the chunk it runs, each with
   * room to double. None for `create`. */
  lists?: Lists;
  /** What a barrier of the run holds of the lists (`fileBarrier`, `replicaBarrier`;
   * `NO_BARRIER` for `create`, which runs no tick and keeps only the section it builds). Barriers
   * that change no list when not given (`STILL_BARRIER`). */
  barrier?: Barrier;
  /** Whether the file is a part of a network: its map of where each synapse is (`located`) is a
   * hash map of the entries, not one record a synapse. */
  part?: boolean;
  totalRam: bigint;
  ramBudget?: bigint;
  gpuBudget?: bigint;
  maxBuffer: bigint;
  maxBinding: bigint;
  shared: boolean;
};

export type Planned = {
  perNode: bigint;
  /** Host bytes of a tick's edits of synapses, held whole in every tier: the chunks get the RAM
   * budget less them. */
  edits: bigint;
  /** Host bytes of a tick's synapses to add, held whole in every tier like the edits. */
  connects: bigint;
  /** The most bytes the section may take in the run (`listsBound`): its length, room for it to
   * double as synapses move, and what the barriers append past the room before the run stops. */
  section: bigint;
  /** The RAM the lists take for the run (`listReserve`): the section as it may grow (twice on
   * shared memory, where the GPU's views are RAM too), the map of where each synapse is, and
   * what a barrier holds for each synapse that moves and each synapse to add. The chunks get the
   * RAM budget less it. */
  sectionRam: bigint;
  /** GPU bytes of a neuron in a chunk: its records and an index for each synapse in the list of
   * those a tick changed. A chunk's staging buffer for their records comes on top. */
  gpuPerNode: bigint;
  graph: bigint;
  ram: bigint;
  gpu: bigint;
  bindingCap: bigint;
  /** Largest chunk each bound allows, in neurons. */
  bounds: [string, bigint][];
  copies: number;
  /** Host bytes of the chunk copies in the ram tier, when a chunk fits at all. */
  ramTierHost?: bigint;
  fitsRam: boolean;
} & (
  | { error: string }
  | {
      error?: undefined;
      tier: Tier;
      raw: bigint;
      cap: bigint;
      chunks: bigint;
      /** GPU bytes of the view buffer: the largest view of a chunk's lists, doubled. */
      views: bigint;
    }
);

// Math.min doesn't take bigints.
const min = (...values: bigint[]) => values.reduce((a, b) => (b < a ? b : a));

/** Largest staging buffer the records of the changed synapses are gathered into: 16 MiB. */
const STAGING_BYTES = 16n << 20n;

/** How many times its length a run keeps for the synapseTarget section in RAM, and for the view
 * of a chunk's lists on the GPU: the section or the view, and room for it to double as synapses
 * move (`SECTION_RESERVE` in rust/src/domain/plan/); a barrier whose holes outweigh the entries
 * compacts the section. Lists that outgrow the room (synapses added with `connect`) stop the run
 * at the end of that tick, the file whole; the next run plans for them as they are. */
export const SECTION_RESERVE = 2n;

/** Bytes the section may grow by before its lists outgrow the room a run plans for them
 * (`section_room`): one section. */
export const sectionRoom = (section: bigint) => section * (SECTION_RESERVE - 1n);

/** Bytes of one list entry in a space of `dimensions` dimensions: the source's coordinates, the
 * synapse's index and the link (`entry_bytes` in rust/src/domain/synapse_target/). */
export const listEntryBytes = (dimensions: number) => BigInt(2 * dimensions + 12);

/** Host bytes a barrier holds for each synapse whose change of destination it takes: its 16-byte
 * own move, its 24-byte join and two 16-byte links written, each in a vector that may hold twice
 * its length, and four 16-byte byte ranges for a write of the file tier (`MOVE_HOST_BYTES`). */
export const MOVE_HOST_BYTES = 2n * (16n + 24n + 2n * 16n) + 4n * 16n;

/** Host bytes of an edit's change of destination, 48 bytes in a vector that may hold twice its
 * length (`EDITED_HOST_BYTES`). */
export const EDITED_HOST_BYTES = 2n * 48n;

/** Host bytes a barrier holds for each synapse to add that may join the lists: its 16-byte
 * `Connect`, its join and its link, each twice, and two byte ranges (`CONNECT_LIST_BYTES`). */
export const CONNECT_LIST_BYTES = 2n * (16n + 24n + 16n) + 2n * 16n;

/** Host bytes of a part's map of where each synapse is, per list entry, at most: a hash map
 * while it grows (`LOCATED_ENTRY_BYTES`). */
export const LOCATED_ENTRY_BYTES = 88n;

/** Host bytes of a whole network's map of where each synapse is, per synapse: a u32 record
 * (`DENSE_LOCATED_BYTES`). */
export const DENSE_LOCATED_BYTES = 4n;

/** Bytes of one change of destination in a replica's batch (`DESTINATION_RECORD_BYTES`). */
export const DESTINATION_RECORD_BYTES = 33n;

/** What a barrier of a run holds for its lists (`Barrier` in rust/src/domain/plan/): the synapses whose
 * moves it takes, the edits that may set a destination, the synapses to add, the barriers whose
 * appends the lists may hold past the room, and a replica's log and the bytes of the changes of
 * destination its batches keep. */
export type Barrier = {
  /** Whether ticks run: then the section has its room. `create` runs none. */
  ticks: boolean;
  moves: bigint;
  edits: bigint;
  connects: bigint;
  pastRoom: bigint;
  log: bigint;
  logged: bigint;
};

/** No barrier: `create`, which runs no tick and keeps the section it builds, nothing more. */
export const NO_BARRIER: Barrier = {
  ticks: false,
  moves: 0n,
  edits: 0n,
  connects: 0n,
  pastRoom: 0n,
  log: 0n,
  logged: 0n,
};

/** Barriers that change no list: a run keeps the section and its room. */
export const STILL_BARRIER: Barrier = { ...NO_BARRIER, ticks: true };

/** The barrier of a run of one process over a file of `nodes` neurons of `edges` synapses each
 * (`Barrier::of_file`): every synapse may move, every neuron may set `changes` destinations and
 * add a synapse, and one barrier may append past the room. */
export const fileBarrier = (
  nodes: bigint,
  edges: bigint,
  changes = 0n,
  connects = false,
): Barrier => ({
  ticks: true,
  moves: nodes * edges,
  edits: changes * nodes,
  connects: connects ? nodes : 0n,
  pastRoom: 1n,
  log: 0n,
  logged: 0n,
});

/** The barrier of a replica of a shard of `nodes` neurons, one of `shards` of a network of
 * `network` neurons, which keeps the batches of `log` ticks (`Barrier::of_replica`): it takes the
 * network's changes, which every shard's batch carries to every shard, and a common stop may run
 * one more barrier past the room. */
export function replicaBarrier(
  nodes: bigint,
  network: bigint,
  edges: bigint,
  shards: bigint,
  log: bigint,
  changes = 0n,
  connects = false,
): Barrier {
  const moves = network * edges;
  const edits = changes * network;
  const own = nodes * edges + changes * nodes;
  const kept = (shards - 1n) * own + moves + edits;
  return {
    ticks: true,
    moves,
    edits,
    connects: connects ? network : 0n,
    pastRoom: 2n,
    log,
    logged: (log + 1n) * kept * DESTINATION_RECORD_BYTES,
  };
}

/** The most bytes a section of `section` bytes may take in a run whose barriers are `barrier`,
 * with entries of `entry` bytes (`lists_bound`): itself, its room, and an entry for every synapse
 * that may move or be added, for each barrier past the room. The section alone for `create`. */
export const listsBound = (section: bigint, entry: bigint, barrier: Barrier) =>
  !barrier.ticks
    ? section
    : section +
      sectionRoom(section) +
      barrier.pastRoom * (barrier.moves + barrier.connects) * entry;

/** Host bytes the lists of a file of `nodes` neurons, whose section is `section` bytes long, take
 * in a run whose barriers are `barrier` (`list_reserve`): the section as it may grow, twice on
 * shared memory; the map of where each synapse is, a u32 a synapse of a whole network, else 88
 * bytes an entry that much room holds; what a barrier holds for each move, each edit's change of
 * destination and each synapse to add; and a replica's logged changes. For `create`
 * (`NO_BARRIER`) the section alone, on shared memory too: the GPU holds no view of it. */
export function listReserve(
  section: bigint,
  file: { nodes: bigint; edges: bigint; dimensions: number; part?: boolean; shared: boolean },
  barrier: Barrier,
): bigint {
  if (!barrier.ticks) return section;
  const entry = listEntryBytes(file.dimensions);
  const bound = listsBound(section, entry, barrier);
  const dense = !file.part && file.nodes < 0xffffffffn;
  const room = bound > headsBytes(file.nodes) ? bound - headsBytes(file.nodes) : 0n;
  const located =
    barrier.moves === 0n
      ? 0n
      : dense
        ? file.nodes * file.edges * DENSE_LOCATED_BYTES
        : (room / entry) * LOCATED_ENTRY_BYTES;
  return (
    bound * (file.shared ? 2n : 1n) +
    located +
    barrier.moves * MOVE_HOST_BYTES +
    barrier.edits * EDITED_HOST_BYTES +
    barrier.connects * CONNECT_LIST_BYTES +
    barrier.logged
  );
}

/** The sizes of a file's incoming lists a run plans from (`ListSizes` in
 * rust/src/domain/synapse_target/). */
export type Lists = {
  /** The length of the synapseTarget section, holes included: what the host keeps whole. */
  section: bigint;
  /** The largest view of the lists of a chunk of `chunk` neurons (`largest_view`): its length
   * word, a head for each neuron and the most list bytes that many consecutive neurons hold,
   * wherever they start. 0 for no chunk. */
  largestView: (chunk: bigint) => bigint;
};

/** Bytes of a view's length word and of the heads of `nodes` lists (`heads_bytes`). */
export const headsBytes = (nodes: bigint) => 8n + 8n * nodes;

/** The lists of a file whose neurons' lists take `perRecord` bytes each, in neuron order, in a
 * section of `section` bytes (the heads and the lists when not given: one with no holes). */
export function listSizes(perRecord: bigint[], section?: bigint): Lists {
  const before: bigint[] = [0n];
  for (const bytes of perRecord) before.push(before[before.length - 1] + bytes);
  const records = BigInt(perRecord.length);
  return {
    section: section ?? headsBytes(records) + before[perRecord.length],
    largestView: chunk => {
      const count = chunk < records ? chunk : records;
      if (count === 0n) return 0n;
      const width = Number(count);
      let most = 0n;
      for (let start = 0; start + width < before.length; start++) {
        const bytes = before[start + width] - before[start];
        if (bytes > most) most = bytes;
      }
      return headsBytes(count) + most;
    },
  };
}

/** The lists of a file of `nodes` neurons whose lists all take `perRecord` bytes, in a section
 * with no holes: `listSizes` of a uniform in-degree, without an array as long as the network. */
export function uniformLists(nodes: bigint, perRecord: bigint): Lists {
  return {
    section: headsBytes(nodes) + nodes * perRecord,
    largestView: chunk => {
      const count = chunk < nodes ? chunk : nodes;
      return count === 0n ? 0n : headsBytes(count) + count * perRecord;
    },
  };
}

/** The refusal of lists that take `reserves` bytes of RAM for a run (`listReserve`) when they
 * pass the RAM budget `ram`; undefined when they fit. One is a file's, several the parts of a
 * network run together (`check_sections_in_ram` in rust/src/domain/plan/, which a run checks from the
 * headers before it reads a list). `log` is a replica's, whose batches are counted too; `create`
 * that of the section of a new file, built in RAM. */
export function sectionsInRamError(
  reserves: bigint[],
  shared: boolean,
  ram: bigint,
  log?: bigint,
  create = false,
): string | undefined {
  const reserved = reserves.reduce((sum, reserve) => sum + reserve, 0n);
  if (reserved <= ram) return undefined;
  if (create)
    return `the synapseTarget section of the new file, built in RAM, needs ${reserved} bytes of host memory, more than the RAM budget of ${ram} (pass --ram-budget, or split the network into shards with --shard)`;
  if (reserves.length > 1)
    return `the synapseTarget sections of the parts, room for them to double and what a barrier holds of them, kept in RAM for the run, need ${reserved} bytes, more than the budget of ${ram} (pass --ram-budget)`;
  const copy = shared ? ' (its GPU copy is RAM too)' : '';
  if (log !== undefined)
    return `the synapseTarget section, room for it to double and what a barrier holds of it, and the changes of destination of the batches of the last ${log} ticks (the network file's log), kept in RAM for the run, need ${reserved} bytes of host memory${copy}, more than the RAM budget of ${ram} (pass --ram-budget, or set a shorter log in the network file)`;
  return `the synapseTarget section, room for it to double and what a barrier holds of it, kept in RAM for the run, need ${reserved} bytes of host memory${copy}, more than the RAM budget of ${ram} (pass --ram-budget, or split the network into shards with --shard)`;
}

/** GPU bytes of the view buffer of chunks of `chunk` neurons: their largest view, and as much
 * again for the lists to grow into (`view_capacity`). 0 without lists. */
export const viewCapacity = (lists: Lists | undefined, chunk: bigint) =>
  lists === undefined ? 0n : SECTION_RESERVE * lists.largestView(chunk);

/** Bytes of a synapse record in the staging buffer: whole words. */
const packed = (edge: bigint) => ((edge + 3n) / 4n) * 4n;

/** Records the staging buffer of a chunk of `chunk` neurons holds: whole records in the smaller
 * of the chunk's synapse bytes and 16 MiB, at least one. */
export function stagingRecords(edge: bigint, edges: bigint, chunk: bigint): bigint {
  const records = min(chunk * edges * edge, STAGING_BYTES) / packed(edge);
  return records > 1n ? records : 1n;
}

/** Words of one record of the edit outbox in a space of `dimensions` dimensions: the source's
 * position, the index, the flags, two info words, the destination's position, the neuron that
 * asked and its `k` (`record_words` in rust/src/domain/edit.rs). */
export const editRecordWords = (dimensions: number) => BigInt(2 * dimensions + 6);

/** GPU bytes per neuron of the edit outbox: room for its `changes` edits. */
export const editBytesPerNode = (dimensions: number, changes: bigint) =>
  changes * editRecordWords(dimensions) * 4n;

/** Host bytes of one edit of a synapse: a tick's edits are held as `Edit`s until the barrier
 * (`EDIT_HOST_BYTES` in rust/src/domain/plan/). */
export const EDIT_HOST_BYTES = 48n;

/** Words of one record of the connect outbox in a space of `dimensions` dimensions: the
 * destination's position and the neuron that asked (`connect_record_words` in
 * rust/src/engine/chunk_processor/). */
export const connectRecordWords = (dimensions: number) => BigInt(dimensions + 1);

/** GPU bytes per neuron of the connect outbox: room for the synapse it may ask to add, with
 * `connect`. */
export const connectBytesPerNode = (dimensions: number, connects: boolean) =>
  connects ? connectRecordWords(dimensions) * 4n : 0n;

/** Host bytes of one synapse a neuron asks to add, at the barrier: a `Connect` of 16 bytes as the
 * processor collected it and as `route_connects` copied it, and the 24-byte entry `apply_barrier`
 * sorts with the moves (`CONNECT_HOST_BYTES` in rust/src/domain/plan/). */
export const CONNECT_HOST_BYTES = 56n;

/** GPU bytes per neuron, besides the staging buffer: the records, an index of 4 bytes for each
 * synapse in the list of those a tick changed, its edits in the edit outbox and its synapse to add
 * in the connect outbox. */
export function gpuBytesPerNode(
  edge: bigint,
  edges: bigint,
  dimensions: number,
  changes = 0n,
  connects = false,
): bigint {
  return (
    NODE_BYTES +
    edge * edges +
    4n * edges +
    editBytesPerNode(dimensions, changes) +
    connectBytesPerNode(dimensions, connects)
  );
}

/** GPU bytes of a chunk of `chunk` neurons: theirs and the staging buffer. */
export function gpuBytesOfChunk(
  edge: bigint,
  edges: bigint,
  dimensions: number,
  chunk: bigint,
  changes = 0n,
  connects = false,
): bigint {
  return (
    chunk * gpuBytesPerNode(edge, edges, dimensions, changes, connects) +
    stagingRecords(edge, edges, chunk) * packed(edge)
  );
}

/** The largest chunk whose GPU bytes, with its view buffer, fit `budget` and whose view buffer
 * fits one binding of `bindingCap` bytes, by bisection: both grow with the chunk. */
function chunkInGpuBudget(input: PlanInput, budget: bigint, bindingCap: bigint): bigint {
  const { edge, edges, dimensions } = input;
  const changes = input.changes ?? 0n;
  const connects = input.connects ?? false;
  const fitsIn = (chunk: bigint) => {
    const views = viewCapacity(input.lists, chunk);
    return (
      views <= bindingCap &&
      gpuBytesOfChunk(edge, edges, dimensions, chunk, changes, connects) + views <= budget
    );
  };
  // No chunk is larger than the file.
  const most = budget / gpuBytesPerNode(edge, edges, dimensions, changes, connects);
  let fits = 0n;
  let tooLarge = (most < input.nodes ? most : input.nodes) + 1n;
  while (tooLarge - fits > 1n) {
    const middle = fits + (tooLarge - fits) / 2n;
    if (fitsIn(middle)) fits = middle;
    else tooLarge = middle;
  }
  return fits;
}

/** Host bytes the lists of the file `input` plans take for the run (`listReserve`). */
const reserveOf = (input: PlanInput) =>
  listReserve(input.lists?.section ?? 0n, input, input.barrier ?? STILL_BARRIER);

function capacity(
  input: PlanInput,
  bindingCap: bigint,
  gpu: bigint,
  ram: bigint,
  host: bigint,
  held: bigint,
) {
  const edgeBytes = input.edge * input.edges;
  const changes = input.changes ?? 0n;
  const sectionRam = reserveOf(input);
  // The edit and connect outboxes are buffers too, and may be larger per neuron than the
  // synapses.
  const editBytes = editBytesPerNode(input.dimensions, changes);
  const connectBytes = connectBytesPerNode(input.dimensions, input.connects ?? false);
  const outboxBytes = editBytes > connectBytes ? editBytes : connectBytes;
  // The section and a tick's edits and synapses to add are held whole: the chunks get the rest.
  const ramLeft = ram - sectionRam > held ? ram - sectionRam - held : 0n;
  const kept = (input.barrier ?? STILL_BARRIER).ticks
    ? 'the synapseTarget section, room for it to double and what a barrier holds of it, kept for the run,'
    : 'the synapseTarget section the new file is built with,';
  const asked = !input.connects
    ? `a tick's edits of synapses (CHANGES = ${changes})`
    : changes === 0n
      ? "a tick's synapses to add (connect)"
      : `a tick's edits of synapses (CHANGES = ${changes}), its synapses to add (connect)`;
  const bounds: [string, bigint][] = [
    ['binding ÷ neuron bytes', bindingCap / NODE_BYTES],
    ['binding ÷ synapse bytes', bindingCap / (outboxBytes > edgeBytes ? outboxBytes : edgeBytes)],
    ["GPU budget, with the chunk's doubled view", chunkInGpuBudget(input, gpu, bindingCap)],
    ['(RAM budget − lists − edits − connects) ÷ copies', ramLeft / host],
  ];
  if (bounds[0][1] === 0n || bounds[1][1] === 0n) {
    return {
      bounds,
      error: `one node's edges need ${edgeBytes} bytes, more than the GPU's per-buffer limit of ${bindingCap}`,
    };
  }
  const views = viewCapacity(input.lists, 1n);
  if (views > bindingCap) {
    return {
      bounds,
      error: `the incoming lists of one node and room for them to double, on the GPU with its chunk, need ${views} bytes, more than the GPU's per-buffer limit of ${bindingCap}`,
    };
  }
  if (bounds[2][1] === 0n) {
    const node = gpuBytesOfChunk(
      input.edge,
      input.edges,
      input.dimensions,
      1n,
      changes,
      input.connects ?? false,
    );
    return {
      bounds,
      error:
        views > 0n
          ? `the incoming lists of one node and room for them to double, on the GPU with its chunk, and one node need ${views} + ${node} bytes, more than the GPU budget of ${gpu} (pass --gpu-budget)`
          : `one node needs ${node} bytes, more than the GPU budget of ${gpu}`,
    };
  }
  if (bounds[3][1] === 0n) {
    let error = `one node needs ${host} bytes of host memory, more than the RAM budget of ${ram} (pass --ram-budget)`;
    if (sectionRam > 0n && held > 0n) {
      error = `${kept} ${asked} and one node need ${sectionRam} + ${held} + ${host} bytes of host memory, more than the RAM budget of ${ram} (pass --ram-budget)`;
    } else if (sectionRam > 0n) {
      error = `${kept} and one node need ${sectionRam} + ${host} bytes of host memory, more than the RAM budget of ${ram} (pass --ram-budget)`;
    } else if (held > 0n) {
      error = `${asked} and one node need ${held} + ${host} bytes of host memory, more than the RAM budget of ${ram} (pass --ram-budget)`;
    }
    return { bounds, error };
  }
  const raw = min(...bounds.map(bound => bound[1]), input.nodes);
  // A multiple of 4 neurons never splits a word; a single chunk has no inner boundaries.
  const cap = raw === input.nodes || raw < 4n ? raw : (raw / 4n) * 4n;
  return { bounds, raw, cap };
}

export function plan(input: PlanInput): Planned {
  const ram = input.ramBudget ?? input.totalRam / 2n;
  const bindingCap = min(input.maxBinding, input.maxBuffer, 4294967292n);
  const gpu = input.gpuBudget ?? (input.shared ? min(input.maxBuffer, ram / 4n) : input.maxBuffer);
  const perNode = NODE_BYTES + input.edge * input.edges;
  const gpuPerNode = gpuBytesPerNode(
    input.edge,
    input.edges,
    input.dimensions,
    input.changes,
    input.connects,
  );
  const graph = input.nodes * perNode;
  const edits = (input.changes ?? 0n) * input.nodes * EDIT_HOST_BYTES;
  const connects = input.connects ? input.nodes * CONNECT_HOST_BYTES : 0n;
  const held = edits + connects;
  // The section as it may grow, and what the barriers hold of it (`plan::list_reserve`).
  const barrier = input.barrier ?? STILL_BARRIER;
  const section = listsBound(input.lists?.section ?? 0n, listEntryBytes(input.dimensions), barrier);
  const sectionRam = reserveOf(input);
  // The RAM the chunks may take.
  const forChunks = ram - sectionRam > held ? ram - sectionRam - held : 0n;
  // On shared memory the GPU's buffers are RAM too.
  const host = (file: boolean) =>
    (2n + (file ? 1n : 0n)) * perNode + (input.shared ? gpuPerNode : 0n);

  const sizes = {
    perNode,
    edits,
    connects,
    section,
    sectionRam,
    gpuPerNode,
    graph,
    ram,
    gpu,
    bindingCap,
  };
  // The section is kept whole in RAM: past the budget, nothing else counts.
  const log = barrier.logged > 0n ? barrier.log : undefined;
  const tooLarge = sectionsInRamError([sectionRam], input.shared, ram, log, !barrier.ticks);
  if (tooLarge !== undefined) {
    return { ...sizes, bounds: [], copies: 2, fitsRam: false, error: tooLarge };
  }
  const inRam = capacity(input, bindingCap, gpu, ram, host(false), held);
  const ramTierHost = inRam.error === undefined ? inRam.cap * host(false) : undefined;
  const fitsRam = ramTierHost !== undefined && graph + ramTierHost <= forChunks;
  const chosen = fitsRam ? inRam : capacity(input, bindingCap, gpu, ram, host(true), held);
  const common = {
    ...sizes,
    bounds: chosen.bounds,
    ramTierHost,
    fitsRam,
  };
  if (chosen.error !== undefined) {
    return { ...common, copies: 2, error: chosen.error };
  }
  const tier: Tier = fitsRam ? (chosen.cap === input.nodes ? 'gpu' : 'ram') : 'file';
  return {
    ...common,
    copies: 2 + (tier === 'file' ? 1 : 0),
    tier,
    raw: chosen.raw,
    cap: chosen.cap,
    chunks: (input.nodes + chosen.cap - 1n) / chosen.cap,
    views: viewCapacity(input.lists, chosen.cap),
  };
}
