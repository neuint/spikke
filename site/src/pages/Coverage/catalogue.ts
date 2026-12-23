// The catalogue of the end-to-end tests of the `spikke` binary (rust/tests/cli.rs), which the
// coverage page draws: what each test sets up, what it asserts, in which tiers it runs and which
// animation shows it. One entry for each `#[test]` of that file, keyed by its name: the test of
// this folder fails when a test is missing here or is listed here and is not in the file, so an
// end-to-end test that is added, renamed or removed needs its entry changed here.

/** The three places a graph is processed in: as `tier: X` is printed in the plan line. */
export type Tier = 'gpu' | 'ram' | 'file';

/**
 * How the binary is run: `create`, `refusal` and `helper` need no tick (a refusal that is pinned
 * in a tier lists it), `helper` is a test of the test harness and not of the binary.
 */
export type Mode =
  | 'create'
  | 'one file'
  | 'shards together'
  | 'processes'
  | 'replicas'
  | 'monitor'
  | 'refusal'
  | 'helper';

export type Picture =
  | 'tiers'
  | 'shards'
  | 'votes'
  | 'interrupt'
  | 'monitor'
  | 'refusal'
  | 'model'
  | 'edges'
  | 'records'
  | 'targets';

/** Chunks and tiers: a graph in one space, run in place for some ticks (0 when only created). */
export interface TiersDetail {
  kind: 'tiers';
  space: string;
  edges: number;
  ticks: number;
}

/** A network cut into parts (shards), run together or each on its own. */
export interface ShardsDetail {
  kind: 'shards';
  space: string;
  edges: number;
  parts: number;
  ticks: number;
  together: boolean;
  /** The parts that run, when they are not all of them (each on its own when not together). */
  runs?: number[];
}

/** What is wrong with a replica in a run, when something is. */
export type ReplicaRole =
  | 'lies'
  | 'slow'
  | 'fault'
  | 'away'
  | 'late'
  | 'cut off'
  | 'relays'
  | 'stopped';

/** One replica of a shard in a run of several processes. */
export interface ReplicaDetail {
  /** The replica's name: the shard's number and a letter, `0a`. */
  name: string;
  role?: ReplicaRole;
  /**
   * The tick it starts to lie from, flips a bit in, is started after (at least), or is stopped
   * at (some tick from it on), by `role`.
   */
  fromTick?: number;
  /** How long it waits before every tick, for `slow`. */
  delayMs?: number;
  /** The replicas it cannot reach. */
  cutOff?: string[];
  /** Its own tier, when the replicas of the run are not all in the same one. */
  tier?: Tier;
}

/** A shard of a run of replicas, with the number of equal votes that commit one of its ticks. */
export interface VoteShard {
  quorum: number;
  replicas: ReplicaDetail[];
}

/** Replicas that vote on the digest of every tick. */
export interface VotesDetail {
  kind: 'votes';
  space: string;
  edges: number;
  ticks: number;
  shards: VoteShard[];
  /** How many times a tick without a quorum is computed again (the network file's `retries`). */
  retries?: number;
  /** The tick from which another network file holds. */
  manifestChangeAt?: number;
}

/**
 * What the test finds of the file after the Ctrl-C: removed or never created, complete, a run
 * that ended at the end of the tick it was in, still "being written", or as it was.
 */
export type InterruptOutcome =
  | 'removed'
  | 'not created'
  | 'complete'
  | 'ends at a tick'
  | 'corrupted'
  | 'unchanged';

/**
 * Where a Ctrl-C comes in one tier: after chunk step `step`, in a run whose ticks (or creation)
 * go through `chunks` chunks each (all the parts' together). The gpu and ram tiers count a step
 * for each chunk processed and, after the last tick, one for each chunk written; the file tier
 * writes each chunk in the step that processes it.
 */
export interface InterruptStop {
  tier: Tier;
  step: number;
  chunks: number;
}

/** A Ctrl-C: the chunk step it comes at in each tier, and how many are pressed. */
export interface InterruptDetail {
  kind: 'interrupt';
  target: 'new file' | 'run in place' | 'shards together';
  presses: 1 | 2;
  /** Ticks of the run (0 when a file is created). */
  ticks: number;
  /** What the test finds of the file; left out when it checks only what the run prints. */
  outcome?: InterruptOutcome;
  stops: InterruptStop[];
}

/** A monitor over some files, and what runs while it is asked. */
export interface MonitorDetail {
  kind: 'monitor';
  machines: number;
  files: string[];
  run: 'none' | 'one process' | 'replicas';
}

/** A command that is refused, and the message it fails with. */
export interface RefusalDetail {
  kind: 'refusal';
  command: string;
  message: string;
}

/** A model, and the set-up files it was created with. */
export interface ModelDetail {
  kind: 'model';
  model: string;
  setups: string[];
  space: string;
  edges: number;
  ticks: number;
  channels: number;
}

/** Edges that change, by themselves or by the nodes' edits. */
export interface EdgesDetail {
  kind: 'edges';
  model: string;
  space: string;
  edges: number;
  ticks: number;
  change: 'none' | 'own info' | 'moves' | 'edited by nodes';
  /** Whether the edges send signals (the still and nudge models send nothing). */
  sends: boolean;
}

/** The bytes of a file: which part of it the test looks at. */
export interface RecordsDetail {
  kind: 'records';
  space: string;
  edges: number;
  focus: string;
}

/** The lists of the edges that lead to each node (edgeTarget), and what a test does to
 * them: create builds them, a tick reads them, edges move or are added (connect), the lists
 * compact, outgrow the room a run keeps for them in RAM or on the GPU, or are held a chunk's view
 * at a time on the GPU. */
export interface TargetsDetail {
  kind: 'targets';
  model: string;
  space: string;
  edges: number;
  ticks: number;
  lists:
    | 'built'
    | 'read'
    | 'moved'
    | 'connected'
    | 'compacted'
    | 'outgrown'
    | 'view outgrown'
    | 'views';
  /** The network cut into parts, run together or the first alone; the whole when left out. */
  parts?: 'together' | 'alone';
}

/** What an animation shows of a test, one shape for each picture; `kind` is the picture. */
export type PictureDetail =
  | TiersDetail
  | ShardsDetail
  | VotesDetail
  | InterruptDetail
  | MonitorDetail
  | RefusalDetail
  | ModelDetail
  | EdgesDetail
  | RecordsDetail
  | TargetsDetail;

type DetailOf<P extends Picture> = Extract<PictureDetail, { kind: P }>;

interface CaseBase {
  /** The `#[test]` function's name, exactly. */
  name: string;
  /** The heading on the page. */
  group: string;
  mode: Mode;
  /** The tiers it runs in (empty for what never runs a tick). */
  tiers: Tier[];
  /** The tiers of `tiers` whose run does not assert the `tier: X` line (the default plan). */
  tierUnchecked?: Tier[];
  /** Whether replicas vote in it. */
  voting: boolean;
  /** What is set up, with its numbers. */
  scenario: string;
  /** What is asserted, one line each. */
  checks: string[];
  /** For a test marked `#[ignore = "…"]`: the reason, as in the attribute. A known bug. */
  ignored?: string;
}

/** A case: `detail` is the shape of its `picture`. */
export type Case = CaseBase &
  {
    [P in Picture]: { picture: P; detail: DetailOf<P> };
  }[Picture];

const ALL: Tier[] = ['gpu', 'ram', 'file'];

export const CATALOGUE: Case[] = [
  {
    name: 'all_tiers_write_identical_files',
    group: 'Creating',
    mode: 'create',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 7x11x13 space (1001 nodes) with 3 edges per node three times: in the gpu tier (the default), in the ram tier (--gpu-budget 6060) and in the file tier (--gpu-budget 6060 --ram-budget 16K).',
    checks: [
      'Each run prints its tier line; the gpu run also prints "1001 nodes (7x11x13 space) × 3 edges per node" (the only one that asserts it).',
      'The three files have the length of a 7x11x13 file with 3 edges per node and differ only in the network id (bytes 72..80); two new networks never share an id.',
      'The status in the header is complete (0).',
      'Every node counts 0 ticks and every other byte of the nodes, edges and inboxes is 0.',
    ],
    picture: 'tiers',
    detail: { kind: 'tiers', space: '7x11x13', edges: 3, ticks: 0 },
  },
  {
    name: 'five_dimensional_space_in_every_tier',
    group: 'Creating',
    mode: 'create',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 2x3x5x7x11 space (2310 nodes) with 2 edges per node and network id 7 in each tier.',
    checks: [
      'Each run prints "2310 nodes (2x3x5x7x11 space)" and its tier line.',
      'The gpu, ram and file files are byte for byte the same.',
      'The header holds 5 dimensions, the sizes 2, 3, 5, 7 and 11, and 1 for every dimension the space does not use.',
      'Every node counts 0 ticks and the rest of the sections is 0.',
    ],
    picture: 'records',
    detail: { kind: 'records', space: '2x3x5x7x11', edges: 2, focus: 'header' },
  },
  {
    name: 'create_lists_every_edge_at_its_target_in_every_tier',
    group: 'Creating',
    mode: 'create',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 7x11x13 space (1001 nodes) with 3 edges per node, wired at random by the built-in model, as network 5 in each tier (ram with --gpu-budget 6060; file with that and --ram-budget 16K).',
    checks: [
      'Each run prints "done:" and its tier line.',
      'Following the links of the edgeTarget section gives, for every node, the edges that lead to it, by source and then by index: the edge records grouped by destination.',
      'Some node has several edges and some none, and the section is the free pointer, a head per node and an 18-byte entry for each of the 3003 edges.',
      'The gpu, ram and file files are byte for byte the same.',
    ],
    picture: 'targets',
    detail: {
      kind: 'targets',
      model: 'built-in',
      space: '7x11x13',
      edges: 3,
      ticks: 0,
      lists: 'built',
    },
  },
  {
    name: 'a_one_dimension_space_links_unaligned_entries_in_every_tier',
    group: 'Creating',
    mode: 'create',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a space of 64 nodes in one dimension with 3 edges per node, wired at random by the built-in model, as network 5 in each tier (ram with --gpu-budget 300; file with that and --ram-budget 1K): an entry of the lists takes 14 bytes, so most entries and links start inside a word, and the lists are built in chunks of a few nodes.',
    checks: [
      'Each run prints "done:" and its tier line.',
      'Following the links of the edgeTarget section gives, for every node, the edges that lead to it, by source and then by index: the edge records grouped by destination.',
      'Some node has several edges and some none, and the section is the free pointer, a head per node and a 14-byte entry for each of the 192 edges.',
      'The gpu, ram and file files are byte for byte the same.',
    ],
    picture: 'targets',
    detail: {
      kind: 'targets',
      model: 'built-in',
      space: '64',
      edges: 3,
      ticks: 0,
      lists: 'built',
    },
  },
  {
    name: 'parts_have_the_lists_of_the_whole_network_in_every_tier',
    group: 'Creating',
    mode: 'create',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates the 7x11x13 network 5 (3 edges per node, the built-in model) whole and as its three shards 0/3, 1/3 and 2/3 (333, 334 and 334 nodes) in each tier, all in the same tier.',
    checks: [
      'Each creation prints "done:" and its tier line.',
      "The lists of the three parts, one after the other, are the whole file's, and are the edge records of the parts grouped by destination.",
      'Every part lists edges of other parts that lead into it.',
      '`spikke digest` of the three parts equals that of the whole file, and a copy of the whole file whose first entries of two lists trade sources gives another digest.',
    ],
    picture: 'targets',
    detail: {
      kind: 'targets',
      model: 'built-in',
      space: '7x11x13 (whole and shards 0/3, 1/3, 2/3)',
      edges: 3,
      ticks: 0,
      lists: 'built',
      parts: 'together',
    },
  },
  {
    name: 'selected_adapter_is_used',
    group: 'Creating',
    mode: 'create',
    tiers: ALL,
    voting: false,
    scenario:
      'Reads the first line "Adapter 0: …" of `spikke info`, then creates a 7x11x13 graph with 3 edges per node in each tier with --adapter set to that line.',
    checks: ['Each run prints "Using" and the adapter line.', 'Each run prints its tier line.'],
    picture: 'tiers',
    detail: { kind: 'tiers', space: '7x11x13', edges: 3, ticks: 0 },
  },
  {
    name: 'an_edge_takes_two_bytes_for_each_dimension_of_the_space',
    group: 'Creating',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'For eight spaces (30, 5x6, 2x3x5, 2x3x5x2, 2x3x5x2x2, 2x3x5x2x2x2, ten dimensions of 2, and 5x6x1) with 2 edges per node it creates a graph and runs one tick in place in each of three small tiers (gpu; ram with --gpu-budget 300; file with that and --ram-budget 1K), so the chunks of the ram and file tiers cut edge records that share words.',
    checks: [
      'The header holds the edge record size 8, 10, 12, 14, 16, 18, 26 and 10 bytes (a version byte, a u16 per dimension, 5 info bytes; a trailing size of 1 is no dimension).',
      'The file length is the header, the node records, the edge records and the inboxes.',
      'A new file counts 0 ticks and a tick in place counts 1 in every node, with the length unchanged.',
      'Each run prints its tier line, and the ram and file files equal the gpu file.',
    ],
    picture: 'records',
    detail: { kind: 'records', space: '1 to 10 dimensions', edges: 2, focus: 'edge record' },
  },
  {
    name: 'processing_in_place_counts_runs_across_tiers',
    group: 'Ticks',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 7x11x13 graph with 3 edges per node, then runs one tick in place three times, once in each tier (gpu, ram, file) one after the other.',
    checks: [
      'Each run prints the overwrite warning and its tier line.',
      'Afterwards every node counts 3 ticks, and the header tick count is 3.',
      'The status is complete and every other byte is still 0.',
    ],
    picture: 'tiers',
    detail: { kind: 'tiers', space: '7x11x13', edges: 3, ticks: 3 },
  },
  {
    name: 'processing_in_place_counts_ticks_and_keeps_data_in_every_tier',
    group: 'Ticks',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Fills the node, edge and inbox sections of a 7x11x13 graph with a byte pattern that takes every value (a count of 255 wraps to 0), and runs one tick of the still model over it in five plans: gpu, ram, file, ram with one node per chunk (--gpu-budget 101) and file with one node per chunk (--gpu-budget 101 --ram-budget 1K).',
    checks: [
      'Each run prints its tier line and the overwrite warning.',
      'The first info byte of every node is one higher (wrapping), and every other byte of the nodes and the edges, version bytes included, is kept.',
      'The inboxes are read and hold what was sent in the tick: nothing.',
      'The status is complete.',
    ],
    picture: 'records',
    detail: { kind: 'records', space: '7x11x13', edges: 3, focus: 'sections kept byte for byte' },
  },
  {
    name: 'a_last_chunk_smaller_than_the_others_in_every_tier',
    group: 'Tiers',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 7x5x3 space (105 nodes, a multiple neither of 4 nor of the chunks) with 3 edges per node and the ring model (network 75) and runs 3 ticks, in the gpu tier (the GPU runs 4 nodes an invocation, the last 1), in ram (--gpu-budget 2000: chunks of 16 nodes, the last of 9) and in file (--gpu-budget 1000 --ram-budget 2K: chunks of 8, the last of 1).',
    checks: [
      'Creating and running each print their tier line and " per chunk, N chunks" with N = 1, 7 and 14, and the run prints "now at tick 3".',
      'The file length is as expected for 105 nodes and 2 channels.',
      'Every node reads 4 on channel 0 and 2 on channel 1, with sum 8 and last tick 2, and every inbox holds (4, 2).',
      'The ram and file files equal the gpu file.',
    ],
    picture: 'tiers',
    detail: { kind: 'tiers', space: '7x5x3', edges: 3, ticks: 3 },
  },
  {
    name: 'a_space_of_one_node_is_planned_in_the_gpu_tier_whatever_the_budgets',
    group: 'Tiers',
    mode: 'one file',
    tiers: ['gpu'],
    voting: false,
    scenario:
      'Creates a space of one node ("1") with 1 edge (network 1) and runs 2 ticks of the still model, three times with the budgets of each of the gpu, ram and file tiers. A network that is one chunk is never streamed, so every run is in the gpu tier. Then runs it with a RAM budget one byte below what the node needs.',
    checks: [
      'Creating prints "1 nodes (1 space) × 1 edges per node" and the run prints "now at tick 2"; both print "tier: gpu" with every set of budgets.',
      'The file counts 2 ticks and is zero elsewhere (the edge leads to the node itself), and the three files are the same bytes.',
      'A RAM budget of 134 bytes (twice the 30 bytes of its edgeTarget section, and 3 · 25 - 1) is refused with "the edgeTarget section and room for it to double, kept whole for the run, and one node need 60 + 75 bytes of host memory, more than the RAM budget of 134", and the file is unchanged.',
    ],
    picture: 'tiers',
    detail: { kind: 'tiers', space: '1', edges: 1, ticks: 2 },
  },
  {
    name: 'a_run_plans_its_chunks_in_the_budgets_less_its_lists',
    group: 'Tiers',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      "Creates a 7x11x13 graph with 3 edges per node (the still model, whose edges all lead to node 0: node 0's list holds all 3003, and every chunk's view of the lists holds it). A run keeps its 62070-byte edgeTarget section whole in RAM with room for it to double, and on the GPU the view of the chunk it runs, doubled. Runs a tick in place with the budgets of each tier given as they are, each with those added for this file's lists (the GPU budget: twice the largest view of 60 consecutive nodes' lists; the RAM budget: twice the section, twice again on shared memory). Then runs it with --gpu-budget 6060 alone, and with the ram tier's GPU budget and --ram-budget 16K. Then creates its three shards and runs them together with a RAM budget one byte below their sections' reserves together, and with a GPU budget of 3 · 6060 bytes and the doubled views of each part's chunks of 60. (Every other test gives budgets for the chunks, and SPIKKE_TEST_CHUNK_BUDGETS makes the run add what it keeps for the lists.)",
    checks: [
      'With the lists\' reserves added each run overwrites the file and prints its tier line, in 17 chunks in the ram and file tiers, and a "lists: the GPU holds a chunk\'s" line.',
      '--gpu-budget 6060 alone is refused with "the incoming lists of one node and room for them to double, on the GPU with its chunk, and one node need 108140 + 101 bytes, more than the GPU budget of 6060 (pass --gpu-budget)"; --ram-budget 16K with "kept whole in RAM for the run, need 124140 bytes of host memory, more than the RAM budget of 16384"; the file is unchanged.',
      'The parts below their reserves are refused with "the edgeTarget sections of the parts and room for them to double, kept whole in RAM for the run, need …", and are unchanged.',
      'With the ram tier\'s GPU budget and their views each part is in the ram tier, "3 parts overwritten", and each counts one tick.',
    ],
    picture: 'tiers',
    detail: { kind: 'tiers', space: '7x11x13', edges: 3, ticks: 1 },
  },
  {
    name: 'the_gpu_holds_only_the_lists_of_a_chunk',
    group: 'Tiers',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      "Creates a 7x11x13 graph with 3 edges per node (network 1f) with the incoming model, whose edges lead anywhere (lists of uneven lengths) and whose nodes walk their lists in every tick, and runs 3 ticks of a copy in each tier, the budgets given as they are: gpu with the defaults; ram with --gpu-budget 16K, less than the 62070-byte edgeTarget section doubled, which a run had to hold on the GPU before; file with that and --ram-budget 16K plus the section's reserve in RAM.",
    checks: [
      'Each run prints "3 ticks, now at tick 3" and "tier: X (" for its tier.',
      "The lists are of uneven lengths (some longer than 3, some empty), and word 0 of every node is the length of its list: each read its whole list from its chunk's view.",
      'The ram and file files equal the gpu file.',
    ],
    picture: 'targets',
    detail: {
      kind: 'targets',
      model: 'incoming',
      space: '7x11x13',
      edges: 3,
      ticks: 3,
      lists: 'views',
    },
  },
  {
    name: 'a_run_in_pieces_equals_one_run_in_every_tier',
    group: 'Tiers',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a hebb network (7x11x13, 3 edges per node, edges change every tick) and, in each tier, runs 5 ticks in one run on one copy and 2 then 3 ticks on another.',
    checks: [
      'Each run prints "now at tick 2", "now at tick 5" and its tier line.',
      'The header holds 5 ticks.',
      'The run in pieces equals the one run in every tier, and the three tiers give the same file.',
    ],
    picture: 'tiers',
    detail: { kind: 'tiers', space: '7x11x13', edges: 3, ticks: 5 },
  },
  {
    name: 'a_file_moves_between_tiers_between_runs',
    group: 'Tiers',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a hebb network (7x11x13, 3 edges per node) and runs 6 ticks of one copy in one run, and 2 ticks of another copy in the file tier, then 2 in the gpu tier, then 2 in the ram tier.',
    checks: [
      'The runs print "now at tick 2", "now at tick 4" and "now at tick 6" and their tier lines.',
      'The file moved through three tiers equals the one run of 6 ticks.',
    ],
    picture: 'tiers',
    detail: { kind: 'tiers', space: '7x11x13', edges: 3, ticks: 6 },
  },
  {
    name: 'ticks_of_a_model_give_its_closed_form_in_every_tier',
    group: 'Models',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 7x11x13 graph with 3 edges per node (network c0ffee) with the ring model, which has 2 channels, in each tier, and runs 3 ticks and then 2 more in place: 5 in all.',
    checks: [
      'Each run prints its tier line; creating prints "2 inbox values per node"; each run prints "N ticks, now at tick".',
      'The ram and file files equal the gpu file.',
      'The header holds 5 ticks and 2 channels, and the file is 8 bytes of inbox per node longer than the inbox offset.',
      'Every node reads 4 on channel 0 (edges 0 and 2 send 1 and 3 every tick) and 2 on channel 1, with sum 16 and last tick 4.',
      'Every inbox, which holds what the last tick sent, is (4, 2).',
    ],
    picture: 'model',
    detail: {
      kind: 'model',
      model: 'ring',
      setups: [],
      space: '7x11x13',
      edges: 3,
      ticks: 5,
      channels: 2,
    },
  },
  {
    name: 'the_quick_start_pulse_travels_around_its_ring',
    group: 'Models',
    mode: 'one file',
    tiers: ['gpu'],
    voting: false,
    scenario:
      "Does what the guide's quick start says: creates a line of 8 nodes with 1 edge per node with the pulse model (every node leads to the next one, and the first starts with a charge) in the default plan, runs 12 ticks with --record-outputs and then 4 more; then creates the same network from a network file that lists no replicas (space, edges and model) and runs 12 ticks of it with --record-outputs.",
    checks: [
      'Creating prints "all 8 nodes created" and the runs "now at tick 12" and "now at tick 16"; creating the first file and running it print "tier: gpu".',
      'The recording of the 12 ticks holds 1 for node (t - 1) mod 8 in tick t and 0 for every other node: the pulse goes one node further in every tick.',
      'The recording of the 4 ticks more holds ticks 13 to 16 of the same pulse: the file is the whole state of the network.',
      'After 16 ticks every node holds no charge and has counted 2 firings, and the inbox holds 1 for node 0 and 0 for the others.',
      'The run of the network file records the same 12 frames.',
    ],
    picture: 'model',
    detail: {
      kind: 'model',
      model: 'pulse',
      setups: [],
      space: '8',
      edges: 1,
      ticks: 16,
      channels: 1,
    },
  },
  {
    name: 'a_model_reads_its_incoming_lists_in_every_tier',
    group: 'Models',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 7x11x13 graph with 3 edges per node (network 1e) with the incoming model, whose edges lead to nodes picked at random and never move, in each tier, and runs one tick in place: every node walks the list of the edges that lead to it (firstIncoming, incomingSource, nextIncoming).',
    checks: [
      'Each run prints the overwrite warning and its tier line.',
      'The lists are the edge records grouped by destination, some with several edges and some with none, and the edgeTarget section is byte for byte the one create wrote.',
      "Word 0 of every node's info is the length of its list, and word 1 the sum of its sources' coordinate 0.",
      'The ram and file files equal the gpu file.',
    ],
    picture: 'targets',
    detail: {
      kind: 'targets',
      model: 'incoming',
      space: '7x11x13',
      edges: 3,
      ticks: 1,
      lists: 'read',
    },
  },
  {
    name: 'set_up_files_set_versions_that_the_model_reads_and_ticks_keep',
    group: 'Models',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 7x11x13 graph with 3 edges per node (network 7) with the kinds model and two set-up files, kinds_setup then kinds_tenfold, in each tier, then runs 4 ticks with the model alone (the files did their work).',
    checks: [
      'Each creation prints "set-up: " and its tier line; the ram and file files equal the gpu file, new and after the ticks.',
      'The header keeps a non-zero set-up hash.',
      "Node n has the version 10, 20 or 30 by n mod 7 mod 3, a 7 in info byte 8 and the version divided by 10 in byte 9; edge i has version i + 2 and the node's version in its info.",
      'After 4 ticks info bytes 0..4 of node n hold 3 times the sum, for i in 0..3, of the version of node n - i - 1 times (i + 3) (what the three edges before it sent, read in ticks 2 to 4); byte 4 holds its version and byte 5 the 4 ticks.',
      'The ticks change no edge and no version byte.',
    ],
    picture: 'model',
    detail: {
      kind: 'model',
      model: 'kinds',
      setups: ['kinds_setup', 'kinds_tenfold'],
      space: '7x11x13',
      edges: 3,
      ticks: 4,
      channels: 1,
    },
  },
  {
    name: 'set_up_files_are_applied_in_the_order_given',
    group: 'Models',
    mode: 'create',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 7x11x13 graph with the kinds model and the set-up files in the order kinds_tenfold then kinds_setup, in each tier; then the other order, and a creation without a set-up file.',
    checks: [
      'Each creation prints "set-up: " and its tier line, and the three tiers give the same bytes.',
      'Every node has the version of kinds_setup (n mod 7 mod 3 + 1) and the info 7, 0: the later file wins.',
      'The other order gives another set-up hash.',
      'Without a set-up file every version is 0 and the set-up hash in the header is 0.',
    ],
    picture: 'model',
    detail: {
      kind: 'model',
      model: 'kinds',
      setups: ['kinds_tenfold', 'kinds_setup'],
      space: '7x11x13',
      edges: 3,
      ticks: 0,
      channels: 1,
    },
  },
  {
    name: 'the_built_in_model_runs_the_same_in_every_tier',
    group: 'Models',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 7x11x13 graph with 3 edges per node (network 5eed) with the built-in model, which wires at random from the network id, in each tier, and runs 20 ticks in place.',
    checks: [
      'Creating prints "model: built-in" and each run prints its tier line and "now at tick 20".',
      'The ram and file files equal the gpu file.',
      'Some node fired: the inboxes are not all 0.',
      'A network created with the default id is wired differently.',
    ],
    picture: 'model',
    detail: {
      kind: 'model',
      model: 'built-in',
      setups: [],
      space: '7x11x13',
      edges: 3,
      ticks: 20,
      channels: 1,
    },
  },
  {
    name: 'a_space_of_seven_dimensions_gives_the_same_bytes_in_every_tier_and_in_parts',
    group: 'Models',
    mode: 'shards together',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 3x2x3x2x3x2x3 space (648 nodes, edge records of 20 bytes) with 3 edges per node and the built-in model (network 7d) in each tier and runs 6 ticks. Then creates it as three shards and runs copies of them together for 6 ticks in each tier.',
    checks: [
      'Each run prints its tier line, "648 nodes (3x2x3x2x3x2x3 space)" and "now at tick 6".',
      'The ram and file files equal the gpu file.',
      'The header holds 7 dimensions and an edge size of 20; every edge leads to a point of the space and some edge leads past the first point of dimension 6.',
      'Something was sent in the last tick.',
      'The three parts run together print "done: 3 parts overwritten", a plan line per part, and some signals exchanged between parts.',
      'The stitched parts equal the whole file, and `spikke digest` of the parts equals that of the whole at tick 6.',
    ],
    picture: 'shards',
    detail: {
      kind: 'shards',
      space: '3x2x3x2x3x2x3',
      edges: 3,
      parts: 3,
      ticks: 6,
      together: true,
    },
  },
  {
    name: 'a_model_written_for_more_dimensions_runs_in_a_space_of_fewer',
    group: 'Models',
    mode: 'create',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 4x3 space (12 nodes) and a 4x3x2 space (24 nodes) with 1 edge per node and a model written for three dimensions, in each tier (ram with --gpu-budget 100; file with that and --ram-budget 300). The model reads dimensions through getCoordinate and sends each edge one step along dimension 2.',
    checks: [
      'Each run prints "done:" and its tier line.',
      'Node n holds n mod 4 + 100 · (n div 12), so a dimension the space lacks reads as 0.',
      'Node 5 leads to (1, 1) in the 4x3 space and (1, 1, 1) in the 4x3x2 space.',
      'A copy of the model that indexes context.position[2] directly is refused with "Accessing index 2 is out of", and no file is created.',
    ],
    picture: 'model',
    detail: {
      kind: 'model',
      model: 'a model for 3 dimensions',
      setups: [],
      space: '4x3 and 4x3x2',
      edges: 1,
      ticks: 0,
      channels: 1,
    },
  },
  {
    name: 'replicas_vote_on_edges_that_change_themselves',
    group: 'Edge changes',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      "Runs 0a, 1a and 2a of a hebb network (7x11x13, 3 edges per node: its edges change their own info every tick; shard 0 has replicas 0a and 0b) for 30 ticks, 100 ms a tick. 0b's file lost everything after its header; once synced it joins late and takes results, edges with them, until it has caught up. All run in the same tier, in each tier in turn.",
    checks: [
      '`spikke sync` prints "as 1 replica(s) of its shard voted" and brings 0b to a tick between 1 and 29, edges included.',
      'Every replica prints "now at tick 30" and its tier line.',
      'The files equal the whole network after 30 ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 30,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }, { name: '0b', role: 'late' }] },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'replicas_of_a_model_that_edits_agree',
    group: 'Edge changes',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      "Runs a nudge network (7x11x13, 3 edges per node, nodes that edit edges of other shards) as 0a, 1a and 2a for 40 ticks, 100 ms a tick, checkpoint every 5 and shards 0 and 1 of two replicas each, all in the same tier, in each tier in turn (the file tier's RAM budget is 48K: a tick's 333 × 2 edits of 48 bytes are held whole). 0b's file lost everything after its header: `spikke sync` brings it back. When the others are 10 ticks further, 0b is started in the file tier (--gpu-budget 6060 --ram-budget 48K) in every run, and 1b in the run's tier.",
    checks: [
      '`spikke sync` prints "as 1 replica(s) of its shard voted" and the synced shard 0 equals shard 0 of the whole network run to that tick (the edits of the tick it took applied).',
      'Every replica prints "now at tick 40"; 0b prints "tier: file", and 0a, 1a, 2a and 1b the tier of the run.',
      '0a prints "edits to edges that don\'t exist" (node 3 names an edge that does not exist).',
      'Both late replicas took results, edits included, since the log does not reach back.',
      'The files equal the whole network after 40 ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 40,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }, { name: '0b', role: 'late', tier: 'file' }] },
        { quorum: 1, replicas: [{ name: '1a' }, { name: '1b', role: 'late' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'a_replica_that_was_away_applies_the_edits_from_the_log',
    group: 'Edge changes',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      "The run of `a_replica_that_was_away_computes_the_ticks_it_missed_from_the_log` (log 1000, checkpoint 5, 30 ticks, 0b started after tick 5) with the nudge model, whose nodes edit edges of other shards, all replicas in the same tier, in each tier in turn (the file tier's RAM budget is 48K, room for a tick's edits).",
    checks: [
      'Every replica prints "now at tick 30" and its tier line.',
      '0b computed at least 3 ticks from the log, the edits of those ticks coming from the logged batches.',
      'The files equal the whole network after 30 ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 30,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }, { name: '0b', role: 'away', fromTick: 5 }] },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'replicas_of_a_model_that_moves_and_connects_agree',
    group: 'Edge changes',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      "Runs replicas 0a, 0b, 1a and 2a of a 7x11x13 network with 3 edges per node (shard 0 quorum 2: both of its replicas must vote for the same lists), all in the same tier, in each tier in turn: of the nudge_move model for 6 ticks (its nodes move edges of other shards in tick 0: the changes of destination go to every shard in the batches) and of the grow model for 3 ticks (every node adds an edge in every tick: each goes to the shard of its target; 3 ticks stay inside the room). The file tier's RAM budget is 48K for nudge_move and 36K for grow, room for a tick's edits or edges to add.",
    checks: [
      'Every replica prints "now at tick 6" (nudge_move) or "now at tick 3" (grow) and its tier line.',
      "The files equal the whole network's: records, inboxes and lists, the lists being the edges by destination plus those added, with holes of zeros.",
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 6,
      shards: [
        { quorum: 2, replicas: [{ name: '0a' }, { name: '0b' }] },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'a_replica_with_a_fault_in_its_lists_takes_the_committed_ones',
    group: 'Edge changes',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      'Shard 0 has replicas 0a, 0b and 0c with a quorum of 2 (built-in model, 7x11x13, 3 edges per node, 6 ticks), all in the same tier, in each tier in turn. 0c flips one bit of the source of an entry of its lists at the start of tick 2, after it took the digest words of the lists its vote for tick 2 names (SPIKKE_TEST_REPLICA_TARGET_FAULT_AT_TICK); 0a and 0b wait 300 ms a tick and outvote it in tick 3.',
    checks: [
      'Every replica prints "now at tick 6" and its tier line.',
      '0c is told "result of tick 3 is not the committed one", and not of tick 2.',
      'It took one result, whose size printed is that of its shard with its lists; what came is at least the lists and less than the result: its records were the committed ones.',
      'The files equal the whole network after 6 ticks, lists too.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 6,
      shards: [
        {
          quorum: 2,
          replicas: [
            { name: '0a', role: 'slow', delayMs: 300 },
            { name: '0b', role: 'slow', delayMs: 300 },
            { name: '0c', role: 'fault', fromTick: 3 },
          ],
        },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'a_replica_that_was_away_rebuilds_the_lists_from_the_log',
    group: 'Edge changes',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      "The run of `a_replica_that_was_away_computes_the_ticks_it_missed_from_the_log` (log 1000, checkpoint 5, 30 ticks, 0b started after tick 5) with the nudge_move model, whose nodes move edges of other shards in tick 0, into shard 0's lists too; all replicas in the same tier, in each tier in turn (the file tier's RAM budget is 48K).",
    checks: [
      "When 0b starts, 0a's lists at its checkpoint differ from 0b's: tick 0 moved edges into or out of shard 0's lists.",
      'Every replica prints "now at tick 30" and its tier line.',
      '0b warns "behind the others: computing the ticks from 0 from the log": tick 0 came from the log, not from a result taken (one that falls behind again later may take one), and so did at least the 5 ticks the others had completed when it started, its lists following the changes of destination of the logged batches.',
      'The files equal the whole network after 30 ticks, lists too.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 30,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }, { name: '0b', role: 'away', fromTick: 5 }] },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'sync_brings_the_lists_with_the_rest',
    group: 'Edge changes',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      "Runs 0a, 1a and 2a of a nudge_move network (7x11x13, 3 edges per node: its nodes move edges of other shards in tick 0; shard 0 has replicas 0a and 0b; checkpoint 1) for 30 ticks, 100 ms a tick, all in the same tier, in each tier in turn (the file tier's RAM budget is 48K). Everything after the header of 0b's file is lost, its lists too; once 1a's file shows a tick, `spikke sync` brings it back, then 0b joins the run under way. No replica, nor sync, gives up on the others for two minutes (SPIKKE_TEST_GIVE_UP_MS), so a slow start doesn't end the run.",
    checks: [
      '`spikke sync` prints "as 1 replica(s) of its shard voted", says its edgeTarget section is damaged and "they are taken whole", and brings 0b to a tick between 1 and 29 with the status complete.',
      "The synced file's lists are the whole network's of nodes 0..333 at that tick, with holes of zeros, and its records the whole network's.",
      'Every replica prints "now at tick 30" and its tier line; 0b prints "joining a run that is under way, until tick 30".',
      'The files equal the whole network after 30 ticks, lists too.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 30,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }, { name: '0b', role: 'late' }] },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'replicas_compact_the_lists_the_same_way',
    group: 'Edge changes',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      "Runs replicas of a 7x11x13 drift network (3 edges per node: every edge moves in every tick, so every file's lists compact at every even tick; shard 0 quorum 2, log 1000, checkpoint 1) for 14 ticks, all in the same tier, in each tier in turn. Shard 0 has 0a, 0b and 0c: 0a and 0b wait 300 ms a tick, and 0c flips one bit of the source of an entry of its lists at the start of tick 2 (SPIKKE_TEST_REPLICA_TARGET_FAULT_AT_TICK), so it is outvoted and takes the committed lists whole, then compacts them at the barriers that follow. Shard 1 has 1a and 1b: 1b starts once 1a's file is past tick 4 and computes the ticks it missed from the log, compacting ticks among them.",
    checks: [
      'Every replica prints "now at tick 14" and its tier line.',
      '0c is told "result of tick 3 is not the committed one" and took a result; 1b prints "joining a run that is under way, until tick 14" and computed at least 2 ticks from the log.',
      "The files equal the whole network's after 14 ticks, lists too (the edges by destination), and the digest of the replicas a, b and c is the whole network's.",
      'No file has a hole, as after every even tick, and the files of the replicas of a shard are the same byte for byte.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 14,
      shards: [
        {
          quorum: 2,
          replicas: [
            { name: '0a', role: 'slow', delayMs: 300 },
            { name: '0b', role: 'slow', delayMs: 300 },
            { name: '0c', role: 'fault', fromTick: 3 },
          ],
        },
        {
          quorum: 1,
          replicas: [
            { name: '1a', role: 'slow', delayMs: 300 },
            { name: '1b', role: 'late', fromTick: 5 },
          ],
        },
        { quorum: 1, replicas: [{ name: '2a', role: 'slow', delayMs: 300 }] },
      ],
    },
  },
  {
    name: 'replicas_whose_lists_outgrow_their_room_stop_and_resume',
    group: 'Edge changes',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      "Runs replicas 0a, 0b, 1a and 2a of a 7x11x13 grow network (3 edges per node: every node adds an edge in every tick with connect; log 1000, checkpoint 1) for 7 ticks, all in the same tier, in each tier in turn (file: --gpu-budget 6060 --ram-budget 36K, room for a tick's connects), none starting before all are up. Every shard's lists outgrow the room (as much again as the section) in the fourth tick, at the same tick for every replica, as all started from files of the same tick: they stop every replica there, as a Ctrl-C does, before any starts tick 4. Then 0a, 1a and 2a run again for 3 ticks, 300 ms a tick, and 0b is started once they are past tick 4.",
    checks: [
      'Every replica of the first run prints its tier line, "now at tick 4 (stopped for the lists of shard …), 4 tick(s) from tick 0", and fails with "the incoming lists (edgeTarget) grew past the room this run planned for them at tick 4: run again to go on; the next run plans for the lists as they are".',
      "Their files are whole and complete at tick 4, equal to the whole network's at tick 4, lists too, with its digest.",
      'Run again, every replica prints "now at tick 7" and its tier line; 0b prints "joining a run that is under way, until tick 7" and computed at least one tick it missed from the log.',
      "The files equal the whole network's at tick 7, lists too, with its digest.",
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 7,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }, { name: '0b', role: 'late', fromTick: 5 }] },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'replicas_stop_together_when_one_shards_lists_outgrow_their_room',
    group: 'Edge changes',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      "Runs replicas 0a, 0b, 1a and 2a of a 7x11x13 funnel network (3 edges per node: in every tick every node of an even index n adds an edge to node n % 333, so only shard 0's lists grow, by 501 entries a tick) for 8 ticks, all in the same tier, in each tier in turn (file: --gpu-budget 6060 --ram-budget 36K), none starting before all are up. Shard 0's lists outgrow their room (as much again as the section, or a chunk's view) at the barrier of tick 2; shards 1 and 2 never do. Shard 0's replicas stop every replica, as a Ctrl-C does: at tick 3, or at 4 when another shard had started tick 3, which shard 0 computes with its lists in a view buffer grown for them. Then every replica runs again for the ticks left.",
    checks: [
      'Every replica prints its tier line and the same "now at tick N", N 3 or 4.',
      'Shard 0\'s replicas fail with "the incoming lists (edgeTarget) grew past the room this run planned for them at tick 3: run again to go on"; those of shards 1 and 2 with "the incoming lists (edgeTarget) of shard 0 grew past the room its run planned for them: every replica stopped at tick N; run again to go on".',
      "Every file is whole and complete at tick N, equal to the whole network's at tick N, lists too, with its digest.",
      'Run again for 8 − N ticks, every replica prints "now at tick 8" and its tier line, and the files equal the whole network\'s at tick 8, lists too, with its digest.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 8,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }, { name: '0b' }] },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'edges_change_themselves_the_same_in_every_tier',
    group: 'Edge changes',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Runs 5 ticks of a hebb network (7x11x13, 3 edges per node: an edge of a node that fires gains one in its weight) in the gpu tier, then the same new file in ram and file, in pieces (2 + 3 ticks) and as three shards together in each tier.',
    checks: [
      "The header's shape is unchanged by the ticks.",
      "Edge i of a node starts with weight i + 1: after 5 ticks node 0's edge 0 has weight 4 and tick 4, edge 2 weight 6 and tick 4, and node 1's edge 1 weight 4 and tick 3.",
      'Node 3 read (3 + 4) + (1 + 2) + (2 + 3), what the three edges before it sent with the weights they had.',
      'The ram tier and the file tier (their tier lines printed) give the same bytes as the gpu tier, as does a run in pieces.',
      'The shards together print "now at tick 5" and a plan line per part, and put together equal the whole.',
    ],
    picture: 'edges',
    detail: {
      kind: 'edges',
      model: 'hebb',
      space: '7x11x13',
      edges: 3,
      ticks: 5,
      change: 'own info',
      sends: true,
    },
  },
  {
    name: 'a_edge_moves_itself',
    group: 'Edge changes',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      "Creates a space of 8 nodes in one dimension with 1 edge per node and the hop model, in which node 0's edge moves to another node. Runs 6 ticks of it in each of three tiers (ram with --gpu-budget 280 and file with that and --ram-budget 380: chunks of 4 nodes).",
    checks: [
      'Each run prints "now at tick 6" and its tier line.',
      'The file is 8 nodes, 8-byte edges (a version byte, one coordinate and 5 info bytes) and one inbox value each.',
      'Node 1 read 3 and node 2 read 2, the rest 0: an edge sends with the destination it had when the tick began and leads to the new one from the next tick.',
      "Node 2's inbox holds the send of tick 5.",
      "Node 0's edge leads to 2 and every other edge to the next node.",
      "The lists are the edges by destination: node 0's edge left a hole of zeros in the list of node 1 and ends the list of node 2, after node 1's, in a 14-byte entry the file grew by.",
      'The three tiers give the same bytes.',
    ],
    picture: 'edges',
    detail: {
      kind: 'edges',
      model: 'hop',
      space: '8',
      edges: 1,
      ticks: 6,
      change: 'moves',
      sends: true,
    },
  },
  {
    name: 'nodes_edit_edges_the_same_in_every_tier',
    group: 'Edge changes',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates graphs of 8 nodes with 1 edge each in a space of one dimension ("8", edge records of 8 bytes) and of two ("1x8", 10 bytes, so records share words), with the nudge model and the nudge-echo model (whose edges send their info, so the nodes show what a tick read), and runs 4 ticks in the gpu tier and in two tiers with chunks of 4 nodes (ram --gpu-budget 700; file with that and --ram-budget 1160).',
    checks: [
      'Each run prints "now at tick 4", its tier line and "dropped 4 edits": node 3\'s second edit names an edge that does not exist, in each of 4 ticks.',
      "Byte 0 of the edges' info is [23, 13, 23, 23, 23, 23, 13, 23]: edits apply in the order of the edge, then of the node that asked (edge 6 is edited by node 0 (20 + t) first and then by node 7 (10 + t), which wins: 13 = 10 + 3), and edge 1 lost its second edit.",
      'With the nudge model every node read 0; with the echo model the nodes read [41, 41, 21, 41, 41, 41, 41, 21]: a tick reads the edges as the edits of the tick before left them.',
      'The ram and file tiers give the same bytes as the gpu tier.',
    ],
    picture: 'edges',
    detail: {
      kind: 'edges',
      model: 'nudge and nudge-echo',
      space: '8 and 1x8',
      edges: 1,
      ticks: 4,
      change: 'edited by nodes',
      sends: true,
    },
  },
  {
    name: 'shards_that_edit_give_the_whole_network',
    group: 'Edge changes',
    mode: 'shards together',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a network of 8 nodes with 1 edge each (network 5e) with the nudge model and the nudge-echo model, whole and as two shards (0/2 and 1/2), and runs 4 ticks of the whole and of the two shards together in each tier (ram --gpu-budget 700; file with that and --ram-budget 1160, half of each per part).',
    checks: [
      'The whole run prints "dropped 4 edits" and "at tick 4: " in its digest; the nodes read the sums of `nodes_edit_edges_the_same_in_every_tier`.',
      'Each shard run prints "dropped 4 edits" and a plan line per part with its tier.',
      'The digest of the two shards equals the digest of the whole: edits to edges of another shard reach it at the barrier.',
    ],
    picture: 'edges',
    detail: {
      kind: 'edges',
      model: 'nudge and nudge-echo',
      space: '8',
      edges: 1,
      ticks: 4,
      change: 'edited by nodes',
      sends: true,
    },
  },
  {
    name: 'a_tick_that_changes_no_edge_writes_none',
    group: 'Edge changes',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Fills the 5 info bytes of every edge record of a 7x11x13 graph (3 edges per node) with a non-zero pattern, and runs 2 ticks in place of the still model in each tier; the still model changes no edge.',
    checks: [
      'Each run prints its tier line and "processed, 0 edge record(s) written".',
      'The edge section is byte for byte as it was.',
      'The nodes count 2 ticks.',
    ],
    picture: 'edges',
    detail: {
      kind: 'edges',
      model: 'still',
      space: '7x11x13',
      edges: 3,
      ticks: 2,
      change: 'none',
      sends: false,
    },
  },
  {
    name: 'only_changed_edges_are_written',
    group: 'Edge changes',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      "Creates a line of 1000 nodes with 1 edge each (edge records of 8 bytes) and the hop model, in which only node 0's edge changes (it moves), fills the info bytes of every other edge record with a pattern, and runs 6 ticks in each tier.",
    checks: [
      'Each run prints its tier line and "processed, 1 edge record(s) written": the record that changed is written once, in the tick it moved in.',
      "Node 0's edge leads to 2.",
      'Every other edge record keeps the bytes it had.',
    ],
    picture: 'edges',
    detail: {
      kind: 'edges',
      model: 'hop',
      space: '1000',
      edges: 1,
      ticks: 6,
      change: 'moves',
      sends: true,
    },
  },
  {
    name: 'ticks_in_pieces_write_what_one_run_writes',
    group: 'Edge changes',
    mode: 'one file',
    tiers: ['gpu', 'file'],
    voting: false,
    scenario:
      'Creates a hebb network (7x11x13, 3 edges per node: of each row of 7 nodes, the 4 of an even coordinate 0 fire in even ticks, the other 3 in odd ones). Runs 6 ticks in one run in the file tier, then 6 runs of one tick in the file tier over a copy, then 6 ticks in the gpu tier over another copy.',
    checks: [
      'The file-tier run of 6 ticks prints "tier: file" and "processed, N edge record(s)" with N the sum, over the ticks, of 4 · 143 · 3 changed records in even ticks and 3 · 143 · 3 in odd ones.',
      'Each single tick in the file tier writes the count of its own tick.',
      'The gpu tier prints "tier: gpu" and "processed, 3003 edge record(s)": each edge that changed is written once.',
      'The header has tick count 6, and the pieces and the gpu tier equal the one run, byte for byte.',
    ],
    picture: 'edges',
    detail: {
      kind: 'edges',
      model: 'hebb',
      space: '7x11x13',
      edges: 3,
      ticks: 6,
      change: 'own info',
      sends: true,
    },
  },
  {
    name: 'edits_that_move_and_share_words_in_every_tier',
    group: 'Edge changes',
    mode: 'shards together',
    tiers: ALL,
    voting: false,
    scenario:
      "Creates a network of 1x8 (8 nodes, 1 edge each, records of 10 bytes that share words, network 5e) with the nudge-move model: every edge changes its own info every tick, even nodes move edges of the other half of the network (some into the other half) and overwrite the info of their neighbours' edges. Runs 4 ticks, whole and as two shards together, in each tier (ram --gpu-budget 700 and file with that and --ram-budget 1160: the whole in chunks of 4 nodes, the shards in chunks of 2).",
    checks: [
      'Each run prints "now at tick 4" and its tier line (once per part for the shards), and no "dropped": every edit names an edge.',
      'The closed form in every record: an even node read 5 and has 2 waiting in its inbox, an odd one read 1 and 0; the edge of an even node leads 2 on with info [0, 4], that of an odd one 1 on with info [103, 200].',
      'The file grew by four 16-byte entries: the edges moved in tick 0 left a hole of zeros each and joined the lists of where they lead, which are the edges by destination.',
      'The shards put together equal the whole, lists included (each part holds its lists and holes of zeros), and the digest of the shards equals that of the whole ("at tick 4: ").',
      'The digests of the three tiers are the same.',
    ],
    picture: 'edges',
    detail: {
      kind: 'edges',
      model: 'nudge-move',
      space: '1x8',
      edges: 1,
      ticks: 4,
      change: 'edited by nodes',
      sends: true,
    },
  },
  {
    name: 'lists_are_the_inverted_edges_after_every_tick',
    group: 'Edge changes',
    mode: 'shards together',
    tiers: ALL,
    voting: false,
    scenario:
      "Creates networks of 8 nodes with 1 edge each (network 5e), whole and as two halves, with the hop model (node 0's edge moves itself in tick 2) and the nudge-move model (even nodes move edges of the other half in tick 0, then ask for the same destination every tick). Runs 1, 2 and 5 ticks, whole and the halves together, in each tier (hop: ram --gpu-budget 280, file with that and --ram-budget 380; nudge-move: ram --gpu-budget 700, file with that and --ram-budget 1160; the whole in chunks of 4 nodes, each half in chunks of 2).",
    checks: [
      'Each run prints "now at tick N" and its tier line (once per half for the halves).',
      "The whole network's lists are its edges by destination after every run: an edge that moved left the list of the node it led to and ends the list of the one it leads to.",
      'The section holds those lists, a hole of zeros for each move and a 14-byte entry appended for each (hop 0, 0 and 1; nudge-move 4 after every run), with the free pointer at its end.',
      "Each half appended as many entries as it has holes, and the halves' lists put together are the whole network's and the edges of both halves by destination.",
      'The digest of the halves equals that of the whole.',
    ],
    picture: 'targets',
    detail: {
      kind: 'targets',
      model: 'hop and nudge-move',
      space: '8 (whole and halves)',
      edges: 1,
      ticks: 5,
      lists: 'moved',
      parts: 'together',
    },
  },
  {
    name: 'a_shard_run_alone_moves_only_its_own_edges',
    group: 'Edge changes',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates the halves of networks of 8 nodes with 1 edge each (network 5e). Runs half 1/2 of the nudge-move model alone for 1 tick (its nodes ask to move edges of half 0 only), and half 0/2 of the hop model alone for 5 ticks (its node 0 moves its own edge in tick 2), in each tier (nudge-move: ram --gpu-budget 250, file with that and --ram-budget 534; hop: ram --gpu-budget 150, file with that and --ram-budget 190).',
    checks: [
      'Each run prints "now at tick N" and its tier line.',
      "The nudge-move half keeps its lists and the edgeTarget section byte for byte: the move of another half's edge into its node 4 is dropped with the edit.",
      "The hop half's lists are [(7, 0)], [], [(1, 0), (0, 0)] and [(2, 0)]: its own edge moved from node 1 to node 2, and the edge of node 7, of the other half, stays in the list of node 0.",
      'The hop section has one hole and one 14-byte entry more.',
    ],
    picture: 'targets',
    detail: {
      kind: 'targets',
      model: 'nudge-move and hop',
      space: '8 (shards 1/2 and 0/2)',
      edges: 1,
      ticks: 5,
      lists: 'moved',
      parts: 'alone',
    },
  },
  {
    name: 'a_run_stops_cleanly_when_its_lists_outgrow_their_room',
    group: 'Edge changes',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      "Creates a 7x11x13 network with 3 edges per node of the grow model (network d1), in whole and as three shards: every node adds an edge in every tick (connect), so its 62070-byte edgeTarget section grows by an 18-byte entry for each of its 1001 nodes a tick and outgrows the room a run plans for it (as much again) in the fourth; with no holes, a compaction takes nothing back. In each tier (file: --gpu-budget 6060 --ram-budget 71K, room for a tick's connects) it runs the whole for 6 ticks, then 2 more; the same network in six runs of 1 tick; and the three shards together for 6 ticks, then 2 more.",
    checks: [
      'The run of 6 ticks prints its tier line and "4 ticks, now at tick 4", not "Ctrl-C", and fails with "the incoming lists (edgeTarget) grew past the room this run planned for them at tick 4: run again to go on; the next run plans for the lists as they are".',
      'Its file is whole and complete at tick 4: without the connects the lists are the edges by destination, every list holds 3 edges and 4 connects, there is no hole, the section is 4004 18-byte entries longer, and it is byte for byte the file of the runs of one tick at tick 4, with the same digest.',
      'The second run goes on to "2 ticks, now at tick 6" and gives the file of the runs of one tick at tick 6, with the same digest.',
      'The shards together print a tier line each, "3 parts overwritten" and "now at tick 4", fail with the same error, and have the digest of tick 4; their second run reaches tick 6 with the digest of tick 6.',
    ],
    picture: 'targets',
    detail: {
      kind: 'targets',
      model: 'grow',
      space: '7x11x13 (whole and shards 0/3, 1/3, 2/3)',
      edges: 3,
      ticks: 8,
      lists: 'outgrown',
    },
  },
  {
    name: 'a_view_that_outgrows_its_room_stops_the_run_cleanly',
    group: 'Edge changes',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      "Creates a 7x11x13 network with 3 edges per node of the grow model (network d3), whole and as three shards, and adds to each file's edgeTarget section a hole of zeros for each of its entries (3003 for the whole: a 116124-byte section, so no barrier compacts it). Every list gains an 18-byte entry in every tick: the host's room, as much again as the section, lasts until tick 7, but the GPU's view of a chunk of c nodes starts at 8 + 62c bytes with room for as much again, and after 4 ticks takes 8 + 134c. In each tier (file: --gpu-budget 6060 --ram-budget 71K) it runs the whole for 6 ticks, then 2 more; the same network in six runs of 1 tick; and the three shards together for 6 ticks, then 2 more.",
    checks: [
      'The run of 6 ticks prints its tier line and "4 ticks, now at tick 4", not "Ctrl-C", and fails with "the incoming lists (edgeTarget) of nodes 0..c grew to 8 + 134c bytes on the GPU, past the 2 · (8 + 62c) this run holds there for a chunk\'s lists, at tick 4: run again to go on; the next run plans for the lists as they are", c the whole network only in the gpu tier.',
      'Its file is complete at tick 4: every list holds 3 edges and 4 connects, the 3003 holes are still there, and it is byte for byte the file of the runs of one tick at tick 4.',
      'The second run goes on to "2 ticks, now at tick 6" and gives the file of the runs of one tick at tick 6.',
      'The shards together print a tier line each, "3 parts overwritten" and "now at tick 4", fail naming the GPU\'s room for a chunk\'s lists at tick 4, and have the digest of the whole\'s tick 4; their second run reaches tick 6 with the digest of tick 6.',
    ],
    picture: 'targets',
    detail: {
      kind: 'targets',
      model: 'grow',
      space: '7x11x13 (whole and shards 0/3, 1/3, 2/3)',
      edges: 3,
      ticks: 8,
      lists: 'view outgrown',
    },
  },
  {
    name: 'a_model_that_keeps_moving_runs_without_stopping',
    group: 'Edge changes',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 7x11x13 network with 3 edges per node of the drift model: every edge moves one node further in every tick, leaving a hole of 18 bytes for each of its 3003 entries and appending it again. Before compaction a run outgrew its room in the second tick; now a barrier whose holes outweigh the entries in use compacts the lists. In each tier it runs a copy for 12 ticks, and another copy in 12 runs of 1 tick.',
    checks: [
      'The run of 12 ticks prints its tier line and "12 ticks, now at tick 12": it does not stop.',
      'Its lists are the edges by destination, with no hole, in a section of 62070 bytes, its length after create.',
      'After every run of one tick the lists are the edges by destination, there are 3003 holes after an odd tick and none after an even one, and the section is shorter than twice 62070 bytes.',
      'The runs of one tick end with the file of the run of 12, and the three tiers give the same bytes.',
    ],
    picture: 'targets',
    detail: {
      kind: 'targets',
      model: 'drift',
      space: '7x11x13',
      edges: 3,
      ticks: 12,
      lists: 'compacted',
    },
  },
  {
    name: 'parts_compact_on_their_own_and_keep_the_lists_of_the_whole',
    group: 'Edge changes',
    mode: 'shards together',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 7x11x13 network with 3 edges per node of the drift model (network d2), whole and as three shards, and runs the whole and the three shards together a tick at a time for 6 ticks, in each tier. Each file counts its own holes and compacts its own lists.',
    checks: [
      'Every run prints "now at tick N" and its tier line, once per part for the shards, which print "3 parts overwritten".',
      'After every tick the digest of the shards equals that of the whole.',
      'Each shard has a hole for each of its entries (3 per node) after an odd tick and none after an even one.',
      "After every tick the shards' lists put together are the whole's, and the edges by destination.",
    ],
    picture: 'targets',
    detail: {
      kind: 'targets',
      model: 'drift',
      space: '7x11x13 (whole and shards 0/3, 1/3, 2/3)',
      edges: 3,
      ticks: 6,
      lists: 'compacted',
      parts: 'together',
    },
  },
  {
    name: 'a_shard_run_alone_drops_edits_to_other_shards',
    group: 'Edge changes',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates shard 0/2 of a nudge network of 8 nodes with 1 edge each (network 5e: 4 nodes) and runs it alone for 4 ticks in each tier (ram --gpu-budget 250; file with that and --ram-budget 534).',
    checks: [
      'Each run prints "now at tick 4", its tier line and the warning "runs alone: what it sends to the other parts is lost".',
      'It prints "dropped 4 edits to edges that don\'t exist": edits of edges in the other part are dropped and not counted, only node 3\'s edit of an edge that does not exist, once a tick.',
      "Byte 0 of the four edges' info is [23, 13, 13, 0]: its own edges get its own nodes' edits.",
      'The three tiers give the same bytes.',
    ],
    picture: 'edges',
    detail: {
      kind: 'edges',
      model: 'nudge',
      space: '8 (shard 0/2)',
      edges: 1,
      ticks: 4,
      change: 'edited by nodes',
      sends: false,
    },
  },
  {
    name: 'a_model_that_connects_grows_the_same_in_every_tier',
    group: 'Edge changes',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      "Creates an 8x8 network with 2 edges per node of the grow model (network 6a): both edges of a node lead to the next node in dimension 0, and in tick t every node asks (connect) for an edge to the node whose coordinate 0 is its own + t + 1, modulo 8, so every node gains one source a tick, a 16-byte entry. Runs it to tick 5 in each tier (ram --gpu-budget 1300: chunks of 16; file with that and --ram-budget 4484, 900 for the chunks and 64 × 56 for what a barrier holds of a tick's edges to add: chunks of 8), running again whenever the lists outgrow the room a run planned for them (as much again as the 2568-byte section): the first run stops at tick 3.",
    checks: [
      'Every run prints its tier line; every run but the last fails because the lists outgrew their room, at a tick further on each time, and the last prints "now at tick 5": there is more than one run.',
      'The file is complete; every list is its two edges then the connects of ticks 0 to 4 in tick order, from the nodes 1 to 5 back along dimension 0 (index NO_INDEX), and without the connects the lists are the edges by destination.',
      'The section has no hole and is 8 + 8·64 + 7·64·16 bytes long.',
      "Word 0 of every node's info is 2 + 4: the last tick read the connects of ticks 0 to 3.",
      'The ram and file files equal the gpu file.',
    ],
    picture: 'targets',
    detail: {
      kind: 'targets',
      model: 'grow',
      space: '8x8',
      edges: 2,
      ticks: 5,
      lists: 'connected',
    },
  },
  {
    name: 'shards_that_connect_give_the_lists_of_the_whole_network',
    group: 'Edge changes',
    mode: 'shards together',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates an 8x8 network with 2 edges per node of the grow model (network 6b), whole and as three parts of 21, 21 and 22 nodes (rows of 8 cut across, so some connects lead into another part). In each tier (ram --gpu-budget 1300, file with that and --ram-budget 4484: the whole in chunks of 16 and 8, each part in chunks of 3 and 2) runs the whole, then the three parts together, to tick 5, running again whenever the lists outgrow their room.',
    checks: [
      'Every run prints its tier line (once per part for the parts) and the last of each reaches "now at tick 5".',
      "The whole network's lists are the grow model's closed form after 5 ticks.",
      "Each part's section holds its lists and nothing else, and the parts' lists put together are the whole's, in the same order.",
      'The digest of the parts equals that of the whole.',
    ],
    picture: 'targets',
    detail: {
      kind: 'targets',
      model: 'grow',
      space: '8x8 (whole and shards 0/3, 1/3, 2/3)',
      edges: 2,
      ticks: 5,
      lists: 'connected',
      parts: 'together',
    },
  },
  {
    name: 'a_shard_run_alone_drops_connects_to_other_shards',
    group: 'Edge changes',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      "Creates part 0/3 of an 8x8 network with 2 edges per node of the grow model (network 6d: nodes 0 to 20) and runs it alone to tick 5 in each tier (ram --gpu-budget 1300: chunks of 8; file with that and --ram-budget 2076, 900 for the chunks and 21 × 56 for what a barrier holds of a tick's edges to add: chunks of 8), running again whenever the lists outgrow their room.",
    checks: [
      'Every run prints its tier line and the warning "runs alone: what it sends to the other parts is lost"; the last reaches "now at tick 5".',
      "The lists are the closed form for the part's nodes alone: a connect into another part is dropped, and the other parts' nodes ask for none. Node 20 gains the connects of nodes 19 to 16 and not that of node 23; node 16 only those of nodes 20 and 19.",
      "Word 0 of every node's info is the length of its list after 4 ticks.",
      'The ram and file files equal the gpu file.',
    ],
    picture: 'targets',
    detail: {
      kind: 'targets',
      model: 'grow',
      space: '8x8 (shard 0/3)',
      edges: 2,
      ticks: 5,
      lists: 'connected',
      parts: 'alone',
    },
  },
  {
    name: 'inputs_are_read_at_their_tick_in_every_tier_and_split',
    group: 'Inputs and recordings',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Gives a ring network (7x11x13, 3 edges per node, network a7) an input file of five signals (tick 0 to node 5: 100; tick 2 to node 700: -9 and 50; tick 5 to node 5: 7; tick 9 to node 5: 1) and runs it: one tick; 6 ticks in the gpu tier, in ram and in file; 2 + 1 + 3 ticks in three runs; and 6 ticks of its three shards together in each tier. Also 6 ticks without --input.',
    checks: [
      'One tick prints "input: 1 signal(s) for the ticks of this run"; node 5 read 100 and node 6 read 0.',
      'Six ticks print "input: 4 signal(s)" (the signal of tick 9 is not in this run); node 5 read 4 + 7 and node 700 read 4, with the sum of its channel 0 reads 5 · 4 - 9 + 50.',
      'The ram and file tiers print their tier line and give the same bytes as the gpu tier.',
      'Three runs of 2, 1 and 3 ticks give the same bytes as one of 6: every signal is read once.',
      'The shards together give the same bytes as the whole in every tier, with a plan line per part.',
      'Without --input the bytes differ.',
      'A file with a signal for node 1001 is refused with "line 2: node 1001 is not in a network of 1001" and the file is unchanged.',
      '--input while creating is refused with "only apply when ticks of existing files run".',
    ],
    picture: 'records',
    detail: { kind: 'records', space: '7x11x13', edges: 3, focus: 'inputs' },
  },
  {
    name: 'a_recording_holds_the_nodes_after_every_tick',
    group: 'Inputs and recordings',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Runs 3 ticks of a ring network (7x11x13, 3 edges per node, network a8) with --record and --record-nodes 330..340 (ten nodes across the first two of three shards), in the gpu, ram and file tiers, and as the three shards together in each tier.',
    checks: [
      'The run prints "recording nodes 330..340 after every tick" and "recorded 3 tick(s)".',
      'The recording is 48 header bytes and 3 frames of 10 node records, with the magic "spikkrec", first node 330, 10 nodes and first frame tick 1.',
      'Frame k holds the tick count k in info bytes 12..16, and the last frame is what the file holds.',
      'The ram tier, the file tier and the shards together in every tier record the same bytes.',
      'An existing recording is never replaced ("creating the recording").',
      'A shard of nodes 667..1001 asked to record 0..10 is refused with "this run holds nodes 667..1001".',
      '--record-nodes without --record is refused with "--record-nodes needs --record FILE".',
    ],
    picture: 'records',
    detail: { kind: 'records', space: '7x11x13', edges: 3, focus: 'recording' },
  },
  {
    name: 'a_recording_of_outputs_holds_what_the_nodes_returned',
    group: 'Inputs and recordings',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Runs 2 ticks of an echo network (7x11x13, 3 edges per node, network a9; a node outputs 1 + coordinate 0 + 1000 · tick) with --record-outputs and --record-nodes 330..340, as a copy of the whole file and as copies of its three shards together, in each tier.',
    checks: [
      'Each run prints "recording the outputs of nodes 330..340" and "recorded the outputs of 2 tick(s)", and its tier line (once per part for the shards).',
      'The recording has the magic "spikkrec", 4 bytes a record, first node 330 and first frame tick 1.',
      'The frames are 1 + node mod 7 + 1000 · tick for the 10 nodes and 2 ticks, the same for the whole and the parts in every tier.',
    ],
    picture: 'records',
    detail: { kind: 'records', space: '7x11x13', edges: 3, focus: 'recording' },
  },
  {
    name: 'replicas_take_inputs_and_record',
    group: 'Inputs and recordings',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      'Runs a ring network (7x11x13, 3 edges per node) as 0a, 0b, 1a and 2a with a checkpoint every 2 ticks and an input of six signals. First 1a without the input and 2a with it are started: both are refused. Then 1a records nodes 335..341 and outputs of 6 ticks while 0a, 0b and 2a run with the input; then all four run 4 ticks more. All in the same tier, in each tier in turn.',
    checks: [
      'The two replicas that read other input fail with "run with other signals from outside: every replica of a run needs the same --input", after printing their tier line.',
      'Every replica prints "now at tick 6" and its tier line; 1a prints "recorded 6 tick(s)" and "recorded the outputs of 6 tick(s)".',
      "The files equal the whole network run with the same input, and a file never holds an input (a checkpoint is written with the next tick's input already on the GPU).",
      "The node recording of 1a equals the whole network's recording of the same nodes, and its outputs are 1 for every node and tick (the ring model).",
      'Four more ticks print "now at tick 10" and give the whole network after 10 ticks: every signal was read once.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 10,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }, { name: '0b' }] },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'parts_run_together_in_the_file_tier',
    group: 'Shards',
    mode: 'shards together',
    tiers: ['file'],
    voting: false,
    scenario:
      'Runs the three shards of a ring network (7x11x13, 3 edges per node, network b3) together in the file tier, with an input of three signals, --record and --record-outputs of nodes 330..340. A Ctrl-C comes at step 130 (28 chunks of 12 nodes a part: inside tick 2) of a run of 5 ticks. The run is then taken on for 3 ticks, and a forced quit comes at step 50 of a last run.',
    checks: [
      'The first run prints "tier: file" and "stopped by Ctrl-C after 2 of 5 ticks", and warns "now being overwritten, tick by tick".',
      'The shards put together equal the whole network run for 2 ticks, and both recordings equal those of the whole.',
      'Three more ticks print "now at tick 5", give the whole network after 5 ticks (the input of tick 3 read once) and leave every part complete.',
      'The forced quit exits with status 130 and says "interrupted: PART is corrupted" for each part; a run of the parts is then refused with "interrupted".',
    ],
    picture: 'shards',
    detail: { kind: 'shards', space: '7x11x13', edges: 3, parts: 3, ticks: 5, together: true },
  },
  {
    name: 'shards_are_parts_of_one_network',
    group: 'Shards',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates the 7x11x13 network ab (3 edges per node) whole, then its three shards 0/3, 1/3 and 2/3 (333, 334 and 334 nodes) in each tier, and runs a tick in place over each shard on its own in the same tier. Finally it asks for shard 0/3 of a 2 node space.',
    checks: [
      'Creation prints "network 00000000000000ab, shard K/3: nodes a..b of 1001" and its tier line; the run in place prints "done:" and its tier line.',
      'Every shard records the whole space (the dimension count and the sizes) and the network id of the whole network.',
      'The three shards put together are as long as the whole file and every node counts 1 tick, with everything else 0.',
      'A shard that would hold no node (0/3 of 2 nodes) is refused with "would be empty".',
    ],
    picture: 'shards',
    detail: { kind: 'shards', space: '7x11x13', edges: 3, parts: 3, ticks: 1, together: false },
  },
  {
    name: 'parts_created_with_the_same_set_up_files_are_the_whole_network',
    group: 'Shards',
    mode: 'shards together',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 7x11x13 network with the kinds model and the set-up files kinds_setup and kinds_tenfold, whole and run for 4 ticks. Then creates its three shards with the same files in each tier and runs them together for 4 ticks. Last, mixes shards 0 and 1 with a shard 2 made with only kinds_setup.',
    checks: [
      'Each shard creation prints "nodes created" and its tier line.',
      'The new shards put together are the new whole network, and after the run ("4 ticks", a plan line per part with its tier) they are the whole network after 4 ticks.',
      'The mixed shards are refused with "set-up files": the parts of a network must have the same set-up hash.',
    ],
    picture: 'shards',
    detail: { kind: 'shards', space: '7x11x13', edges: 3, parts: 3, ticks: 4, together: true },
  },
  {
    name: 'parts_run_together_give_the_same_bytes_as_the_whole_network',
    group: 'Shards',
    mode: 'shards together',
    tiers: ALL,
    voting: false,
    scenario:
      'For a 7x11x13 network with 3 edges per node, once with the ring model (network a1, 2 channels) and once with the built-in model (network b2), creates the whole network and its three shards. Runs 6 ticks of the whole, and 6 ticks of copies of the shards together in each tier. Then runs the shards themselves for 4 ticks in the gpu tier and 2 more in the ram tier (--gpu-budget 12000).',
    checks: [
      'New shards put together are the new whole file.',
      'Each run prints "done: 3 parts overwritten", a plan line per part with its tier, and a non-zero number of signals between parts.',
      'Shards put together equal the whole after 6 ticks, in every tier and after the 4 + 2 split run.',
      '`spikke digest` of the parts (in reverse order) prints the same line as that of the whole ("network … at tick 6: " and a SHA-256), and reading changes nothing.',
      'A single shard has no digest ("missing: part 1, 2").',
      'Every shard holds tick count 6 and a complete status; one more tick of the whole gives another digest.',
    ],
    picture: 'shards',
    detail: { kind: 'shards', space: '7x11x13', edges: 3, parts: 3, ticks: 6, together: true },
  },
  {
    name: 'unequal_shards_from_a_network_file_give_the_whole_network',
    group: 'Shards',
    mode: 'shards together',
    tiers: ALL,
    voting: false,
    scenario:
      "Writes a network file, net.yaml: network a7, a 7x11x13 space with 3 edges per node, the ring model named from the file's folder, and three shards of 600, 300 and the rest (101) nodes. Creates the whole network a7 with flags, then the shards with `spikke create net.yaml`. Runs copies of the whole and of the three shards together for 5 ticks in each tier.",
    checks: [
      'create prints "network 00000000000000a7, shard K/3: nodes a..b of 1001" for 0..600, 600..900 and 900..1001, and the headers of net.0of3.bin, net.1of3.bin and net.2of3.bin hold first nodes 0, 600 and 900 and 600, 300 and 101 nodes.',
      'The new shards put together are the new whole file, and `spikke digest` prints the same line for both.',
      'Each run of the shards prints "done: 3 parts overwritten", a plan line per part with its tier, and a non-zero number of signals between parts; the whole prints "now at tick 5" and its tier line.',
      'After 5 ticks in every tier the shards put together equal the whole, and their digests are the same line.',
    ],
    picture: 'shards',
    detail: { kind: 'shards', space: '7x11x13', edges: 3, parts: 3, ticks: 5, together: true },
  },
  {
    name: 'create_from_a_network_file_finds_a_shard_by_its_number',
    group: 'Shards',
    mode: 'create',
    tiers: ['gpu', 'ram'],
    voting: false,
    scenario:
      'A network file of a 7x11x13 space with 3 edges per node in 3 equal shards. Runs `spikke create net.yaml --shard 1` from another working folder, twice; then `create net.yaml`, `--shard 9` and `create net.yaml all.bin`. A second file lists a replica for each shard, 1a with `file: data/p1.bin` and `gpu-budget: 12000`: shard 1 is created from it by number, then by `--replica 1a` into an OUT with `--gpu-budget 1G`.',
    checks: [
      'The first run prints "shard 1/3: nodes 333..667 of 1001" and makes net.1of3.bin beside the network file; nothing appears in the working folder and no other shard is made.',
      'The second run fails with "exists"; `create net.yaml` fails with "net.1of3.bin exists" and makes neither of the other two shards.',
      '`--shard 9` fails with "shard 9 is not a shard of the network", and an OUT for three shards with "OUT names one file".',
      'With the replica\'s entry the shard is made in data/p1.bin, in the ram tier ("tier: ram", from its gpu-budget).',
      'By name into OUT with a budget on the command line it is made there in the gpu tier ("tier: gpu"); `--replica 9z` fails with "no replica is named \'9z\'".',
    ],
    picture: 'shards',
    detail: {
      kind: 'shards',
      space: '7x11x13',
      edges: 3,
      parts: 3,
      ticks: 0,
      together: false,
      runs: [1],
    },
  },
  {
    name: 'parts_of_different_splits_are_not_one_network',
    group: 'Shards',
    mode: 'refusal',
    tiers: ['gpu'],
    tierUnchecked: ['gpu'],
    voting: false,
    scenario:
      'Creates the shards of network a8 (7x11x13, 3 edges per node, the still model) from a network file that gives them 600, 300 and 101 nodes, and shard 0/3 of the same network with flags (333 nodes). Runs that shard 0 with shards 1 and 2 of the file, then the three of the file.',
    checks: [
      'The mixed parts are refused: the message has "holds nodes 0..333 and", "starts at node 600" and "follow each other without gaps or overlap".',
      'The refused run changes no file.',
      'The three shards of the file run together: "done: 3 parts overwritten".',
    ],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke third.bin net.1of3.bin net.2of3.bin',
      message: 'follow each other without gaps or overlap',
    },
  },
  {
    name: 'a_part_run_alone_loses_what_it_sends_and_falls_out_of_step',
    group: 'Shards',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a ring network (id c3) of 7x11x13 with 3 edges per node, whole and as three shards. Runs shard 0 alone for one tick in each tier (the gpu tier the shard itself, the others copies). Then tries to run the shards together in several wrong ways.',
    checks: [
      'Each solo run prints "now at tick 1", its tier line and a warning that "what it sends to the other parts is lost, and the other parts\' incoming lists stop matching its edges that move"; the three tiers give the same bytes.',
      'The three shards together are refused with "run together from the same tick", since shard 0 is a tick ahead.',
      'Shards 1 and 2 only are refused with "missing: part 0".',
      'Shard 1 named twice is refused with "is named twice", a copy of it with "are the same part".',
      'A whole network with shards is refused with "aren\'t parts of one network", and a shard of another network with "parts of different networks".',
      'No refused run changes a shard.',
    ],
    picture: 'shards',
    detail: {
      kind: 'shards',
      space: '7x11x13',
      edges: 3,
      parts: 3,
      ticks: 1,
      together: false,
      runs: [0],
    },
  },
  {
    name: 'interrupted_new_file_is_removed',
    group: 'Interrupts',
    mode: 'create',
    tiers: ['ram', 'file'],
    voting: false,
    scenario:
      'Creates a 7x11x13 graph with 3 edges per node and acts as a Ctrl-C after chunk step 19 in the ram tier (17 chunks filled, 2 written) and after step 3 in the file tier (which writes each chunk as it fills it). The gpu tier writes its one chunk in one step, so it is covered by the two tests of a Ctrl-C before and after it.',
    checks: [
      'Each run prints its tier line and fails with "was not created".',
      'The half-written file is removed.',
    ],
    picture: 'interrupt',
    detail: {
      kind: 'interrupt',
      target: 'new file',
      presses: 1,
      ticks: 0,
      outcome: 'removed',
      stops: [
        { tier: 'ram', step: 19, chunks: 17 },
        { tier: 'file', step: 3, chunks: 17 },
      ],
    },
  },
  {
    name: 'ctrl_c_ends_a_run_at_the_end_of_the_tick_it_came_in',
    group: 'Interrupts',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Runs 3 ticks in place over a 7x11x13 graph with 3 edges per node in each tier and acts as a Ctrl-C at chunk step 2 in the gpu tier (its one chunk is a step of each tick: the second tick), 1 in the ram tier (inside the first tick) and 20 in the file tier (17 steps a tick: inside the second tick, where the file is partly a tick ahead).',
    checks: [
      'Each run prints its tier line, "stopped by Ctrl-C after N of 3 ticks" and "now at tick N," with N = 2, 1 and 2: the run finishes the tick it was in.',
      'The file is complete, every node counts N ticks and the header tick count is N.',
      'A new run of the file succeeds ("done:"): it runs on from there.',
    ],
    picture: 'interrupt',
    detail: {
      kind: 'interrupt',
      target: 'run in place',
      presses: 1,
      ticks: 3,
      outcome: 'ends at a tick',
      stops: [
        { tier: 'gpu', step: 2, chunks: 1 },
        { tier: 'ram', step: 1, chunks: 17 },
        { tier: 'file', step: 20, chunks: 17 },
      ],
    },
  },
  {
    name: 'ctrl_c_ends_shards_run_together_at_the_same_tick',
    group: 'Interrupts',
    mode: 'shards together',
    tiers: ALL,
    voting: false,
    scenario:
      "Runs copies of the three shards of a 7x11x13 ring network together for 5 ticks in each tier and acts as a Ctrl-C at chunk step 4 in the gpu tier (the first part's second tick) and 100 in the ram and file tiers (28 chunks a part, 84 steps a tick: inside the second tick).",
    checks: [
      'Each run prints a plan line with its tier for every one of the 3 parts.',
      'Each run prints "stopped by Ctrl-C after 2 of 5 ticks".',
      'The three parts put together equal the whole network after 2 ticks (a whole file run for 2 ticks).',
    ],
    picture: 'interrupt',
    detail: {
      kind: 'interrupt',
      target: 'shards together',
      presses: 1,
      ticks: 5,
      outcome: 'ends at a tick',
      stops: [
        { tier: 'gpu', step: 4, chunks: 3 },
        { tier: 'ram', step: 100, chunks: 84 },
        { tier: 'file', step: 100, chunks: 84 },
      ],
    },
  },
  {
    name: 'ctrl_c_between_ticks_leaves_a_file_that_connects_whole',
    group: 'Interrupts',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      "Creates an 8x8 network with 2 edges per node of the grow model (network 6c), whose nodes each add an edge a tick (connect), and runs it to tick 3 in the gpu tier, the default (its last tick outgrows the room for the lists, which ends no run). In each tier (ram --gpu-budget 1300: 4 chunks; file with that and --ram-budget 4484: 8 chunks) runs a copy for 2 ticks and acts as a Ctrl-C at chunk step 1, inside the run's first tick, tick 3; and another copy for 1 tick.",
    checks: [
      'The run prints its tier line, "stopped by Ctrl-C after 1 of 2 ticks" and "now at tick 4,": it finished tick 3 with its connects.',
      'The file is complete, its tick count is 4, the header gives the section 8 + 8·64 + 6·64·16 bytes, and the file ends where the inboxes and that section do.',
      "The lists are the grow model's closed form after 4 ticks, and the section holds nothing else.",
      'Its digest and its bytes are those of the copy run for 1 tick, which prints its tier line too.',
    ],
    picture: 'interrupt',
    detail: {
      kind: 'interrupt',
      target: 'run in place',
      presses: 1,
      ticks: 2,
      outcome: 'ends at a tick',
      stops: [
        { tier: 'gpu', step: 1, chunks: 1 },
        { tier: 'ram', step: 1, chunks: 4 },
        { tier: 'file', step: 1, chunks: 8 },
      ],
    },
  },
  {
    name: 'ctrl_c_in_the_tick_that_compacts_leaves_the_file_whole',
    group: 'Interrupts',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      "Creates a 7x11x13 network with 3 edges per node of the drift model (every edge moves in every tick) and runs it to tick 1 in the gpu tier, the default: a hole for each of its 3003 entries. In each tier (ram --gpu-budget 6060: 17 chunks; file with that and --ram-budget 16K: 17 chunks) runs a copy for 3 ticks and acts as a Ctrl-C at chunk step 1, inside the run's first tick, tick 1, whose barrier compacts the lists; and another copy for 1 tick.",
    checks: [
      'The run prints its tier line, "stopped by Ctrl-C after 1 of 3 ticks" and "now at tick 2,": it finished the tick that compacts.',
      'The file is complete, its tick count is 2, the header gives the section its length after create, 62070 bytes, and the file ends where the inboxes and that section do.',
      'The lists are the edges by destination, with no hole.',
      'Its digest and its bytes are those of the copy run for 1 tick, which prints its tier line too.',
    ],
    picture: 'interrupt',
    detail: {
      kind: 'interrupt',
      target: 'run in place',
      presses: 1,
      ticks: 3,
      outcome: 'ends at a tick',
      stops: [
        { tier: 'gpu', step: 1, chunks: 1 },
        { tier: 'ram', step: 1, chunks: 17 },
        { tier: 'file', step: 1, chunks: 17 },
      ],
    },
  },
  {
    name: 'interrupt_after_last_chunk_keeps_new_file',
    group: 'Interrupts',
    mode: 'create',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 7x11x13 graph with 3 edges per node in each tier and acts as a Ctrl-C after the last step of the creation: step 2 in the gpu tier, 34 in the ram tier and 17 in the file tier.',
    checks: [
      'Each run prints its tier line and succeeds ("done:"): every byte was written before the Ctrl-C came.',
      'The file is complete and every node counts 0 ticks.',
    ],
    picture: 'interrupt',
    detail: {
      kind: 'interrupt',
      target: 'new file',
      presses: 1,
      ticks: 0,
      outcome: 'complete',
      stops: [
        { tier: 'gpu', step: 2, chunks: 1 },
        { tier: 'ram', step: 34, chunks: 17 },
        { tier: 'file', step: 17, chunks: 17 },
      ],
    },
  },
  {
    name: 'interrupt_after_last_chunk_keeps_overwritten_file',
    group: 'Interrupts',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Runs one tick in place over a 7x11x13 graph in each tier and acts as a Ctrl-C after the last step: 2 in the gpu tier, 34 in the ram tier and 17 in the file tier.',
    checks: [
      'Each run prints its tier line and the overwrite warning and succeeds.',
      'The file is complete and every node counts 1 tick.',
    ],
    picture: 'interrupt',
    detail: {
      kind: 'interrupt',
      target: 'run in place',
      presses: 1,
      ticks: 1,
      outcome: 'complete',
      stops: [
        { tier: 'gpu', step: 2, chunks: 1 },
        { tier: 'ram', step: 34, chunks: 17 },
        { tier: 'file', step: 17, chunks: 17 },
      ],
    },
  },
  {
    name: 'interrupt_while_writing_ram_tier_overwrite_marks_file_corrupted',
    group: 'Interrupts',
    mode: 'one file',
    tiers: ['ram'],
    voting: false,
    scenario:
      'Runs one tick in place over a 7x11x13 graph in the ram tier (--gpu-budget 6060, 17 chunks of 60 nodes) and acts as a Ctrl-C after step 19: 17 chunks processed and 2 written.',
    checks: [
      'The run fails with "is corrupted (2 of 17 chunks done)" and printed "tier: ram".',
      'The status flag in the header stays 1 ("being written").',
      'Nodes 0 and 119 (the two chunks written) count 1 tick, nodes 120 and 1000 still count 0.',
    ],
    picture: 'interrupt',
    detail: {
      kind: 'interrupt',
      target: 'run in place',
      presses: 1,
      ticks: 1,
      outcome: 'corrupted',
      stops: [{ tier: 'ram', step: 19, chunks: 17 }],
    },
  },
  {
    name: 'interrupt_while_processing_new_file_writes_nothing',
    group: 'Interrupts',
    mode: 'create',
    tiers: ['gpu', 'ram'],
    voting: false,
    scenario:
      'Creates a 7x11x13 graph and acts as a Ctrl-C after the chunks are filled and before any is written: step 1 in the gpu tier (its one chunk) and 17 in the ram tier. The file tier writes each chunk as it fills it, so it is covered by `interrupted_new_file_is_removed`.',
    checks: [
      'Each run prints its tier line and fails with "interrupted: nothing was written".',
      'No file is created.',
    ],
    picture: 'interrupt',
    detail: {
      kind: 'interrupt',
      target: 'new file',
      presses: 1,
      ticks: 0,
      outcome: 'not created',
      stops: [
        { tier: 'gpu', step: 1, chunks: 1 },
        { tier: 'ram', step: 17, chunks: 17 },
      ],
    },
  },
  {
    name: 'first_interrupt_is_acknowledged_at_once',
    group: 'Interrupts',
    mode: 'create',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 7x11x13 graph in each tier and acts as a first Ctrl-C at step 1 (gpu), 17 (ram) and 3 (file).',
    checks: [
      'Each run prints its tier line.',
      'The run fails and its error output has "stopping after the current step" and "press Ctrl-C again to quit now".',
    ],
    picture: 'interrupt',
    detail: {
      kind: 'interrupt',
      target: 'new file',
      presses: 1,
      ticks: 0,
      stops: [
        { tier: 'gpu', step: 1, chunks: 1 },
        { tier: 'ram', step: 17, chunks: 17 },
        { tier: 'file', step: 3, chunks: 17 },
      ],
    },
  },
  {
    name: 'second_interrupt_removes_incomplete_new_file',
    group: 'Interrupts',
    mode: 'create',
    tiers: ALL,
    voting: false,
    scenario:
      'Creates a 7x11x13 graph in each tier and acts as two Ctrl-Cs (a forced quit) at step 2 in the gpu tier (right after its one chunk is written, before the file is marked complete), 19 in the ram tier and 3 in the file tier.',
    checks: [
      'Each run prints its tier line, exits with status 130 and prints "stopping after the current step" and "was not created".',
      'The incomplete file is removed.',
    ],
    picture: 'interrupt',
    detail: {
      kind: 'interrupt',
      target: 'new file',
      presses: 2,
      ticks: 0,
      outcome: 'removed',
      stops: [
        { tier: 'gpu', step: 2, chunks: 1 },
        { tier: 'ram', step: 19, chunks: 17 },
        { tier: 'file', step: 3, chunks: 17 },
      ],
    },
  },
  {
    name: 'second_interrupt_while_overwriting_reports_corrupted_file',
    group: 'Interrupts',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Runs one tick in place over a 7x11x13 graph in each tier and acts as two Ctrl-Cs at step 2 (gpu), 19 (ram) and 3 (file), while the file is being overwritten.',
    checks: [
      'Each run prints its tier line, exits with status 130, prints "stopping after the current step" and reports "<tier>.bin is corrupted".',
      'The status flag of the file stays 1 ("being written").',
    ],
    picture: 'interrupt',
    detail: {
      kind: 'interrupt',
      target: 'run in place',
      presses: 2,
      ticks: 1,
      outcome: 'corrupted',
      stops: [
        { tier: 'gpu', step: 2, chunks: 1 },
        { tier: 'ram', step: 19, chunks: 17 },
        { tier: 'file', step: 3, chunks: 17 },
      ],
    },
  },
  {
    name: 'second_interrupt_before_overwrite_reports_unchanged_file',
    group: 'Interrupts',
    mode: 'one file',
    tiers: ['gpu', 'ram'],
    voting: false,
    scenario:
      'Runs one tick in place over a 7x11x13 graph in the gpu and ram tiers and acts as two Ctrl-Cs after the first chunk is processed (step 1), before any is written. The file tier writes each chunk as it processes it, so it is covered by the test of a forced quit while overwriting.',
    checks: [
      'Each run prints its tier line, exits with status 130, prints "stopping after the current step" and reports "<tier>.bin unchanged".',
      'The file is byte for byte as it was.',
    ],
    picture: 'interrupt',
    detail: {
      kind: 'interrupt',
      target: 'run in place',
      presses: 2,
      ticks: 1,
      outcome: 'unchanged',
      stops: [
        { tier: 'gpu', step: 1, chunks: 1 },
        { tier: 'ram', step: 1, chunks: 17 },
      ],
    },
  },
  {
    name: 'ctrl_c_on_one_replica_stops_all_at_the_same_tick',
    group: 'Interrupts',
    mode: 'replicas',
    tiers: ALL,
    voting: false,
    scenario:
      'Runs 0a, 1a and 2a of a built-in network (7x11x13, 3 edges per node), one replica per shard, for 100000 ticks, 50 ms a tick, with a checkpoint every 5. When 1a has written a checkpoint (tick 5 or later) the test sends 1a a real SIGINT. All run in the same tier, in each tier in turn.',
    checks: [
      'Each replica ends successfully with "(stopped by Ctrl-C on a replica)" and its tier line.',
      'The tick they stopped at is between 5 and 100000, the same for all.',
      'The files equal the whole network run for that many ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 100000,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }] },
        { quorum: 1, replicas: [{ name: '1a', role: 'stopped', fromTick: 5 }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'shards_in_processes_of_their_own_give_the_same_bytes_as_the_whole_network',
    group: 'Replicas',
    mode: 'processes',
    tiers: ALL,
    voting: false,
    scenario:
      "Runs the three shards of a 7x11x13 network (3 edges per node) as three processes, one replica each (0a, 1a, 2a) with a network file of quorum 1, for 6 ticks: once with the ring model (network d1, 2 channels) and once with the built-in model (d2), every process in the same tier, in each tier in turn (the tier's place appended to the network id).",
    checks: [
      'Every process prints "now at tick 6, 6 tick(s) from tick 0", "quorum 1 of 1 replica(s)" and its tier line, and sent signals (not "0 signals sent").',
      'The three shard files put together equal the whole network run for 6 ticks in one file, with tick count 6 and a complete status.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 6,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }] },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'replicas_of_unequal_shards_agree_with_the_whole_network',
    group: 'Replicas',
    mode: 'processes',
    tiers: ALL,
    voting: false,
    scenario:
      'A network file gives the three shards of a 7x11x13 ring network (3 edges per node) 600, 300 and 101 nodes, with a replica each (0a, 1a, 2a) whose key file it names. `spikke create net.yaml` makes the shard files, and each replica runs 10 ticks as `spikke run net.yaml --shard K`, all in the same tier, in each tier in turn (the file tier with --ram-budget 4K, which the smallest shard does not fit in either).',
    checks: [
      'Every process prints "now at tick 10, 10 tick(s) from tick 0", "replica \'Ka\' of shard K/3" and its tier line, and sent signals (not "0 signals sent").',
      'The three shard files put together equal the whole network run for 10 ticks in one file.',
      '`spikke digest` of the three files prints the same line as that of the whole network at tick 10.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 10,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }] },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'a_replica_is_found_by_its_shard_number',
    group: 'Replicas',
    mode: 'processes',
    tiers: ['gpu'],
    tierUnchecked: ['gpu'],
    voting: false,
    scenario:
      "A network file in a folder of its own lists replicas 0a, 1a and 2a of a built-in 7x11x13 network (3 edges per node), each with `identity: Ka.key` and `file: data/pK.bin`, paths from the file's folder. The shards are created from it by number and by name. 0a starts with --replica, 2a with --shard 2, and 1a with `spikke run THAT/net.yaml --shard 1 --ticks 3` from another working folder.",
    checks: [
      "create makes data/p1.bin in the network file's folder, at tick 0.",
      'Every replica prints "now at tick 3, 3 tick(s) from tick 0"; the one started with --shard 1 prints "replica \'1a\' of shard 1/3".',
      'data/p1.bin is at tick 3, and nothing is made in the working folder 1a was started from.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 3,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }] },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'replicas_that_cannot_reach_each_other_talk_through_a_third',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ALL,
    voting: false,
    scenario:
      'Runs three replicas, one per shard, of a ring network (7x11x13, 3 edges per node) for 6 ticks, all in the same tier, in each tier in turn. 0a and 1a cannot reach each other (SPIKKE_TEST_REPLICA_UNREACHABLE), so both ask 2a to pass their questions on.',
    checks: [
      'Every replica prints "now at tick 6, 6 tick(s) from tick 0" and its tier line.',
      '0a and 1a asked other replicas to pass their questions on and passed none on for anyone ("and 0 passed on for them").',
      '2a asked nobody ("0 question(s) asked through other replicas") and passed questions on for the others.',
      'The files equal the whole network after 6 ticks, so the signals between shards 0 and 1 went through 2a and were checked against the votes.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 6,
      shards: [
        { quorum: 1, replicas: [{ name: '0a', role: 'cut off', cutOff: ['1a'] }] },
        { quorum: 1, replicas: [{ name: '1a', role: 'cut off', cutOff: ['0a'] }] },
        { quorum: 1, replicas: [{ name: '2a', role: 'relays' }] },
      ],
    },
  },
  {
    name: 'a_question_goes_through_two_replicas_when_one_is_not_enough',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      'Runs four replicas of a ring network (7x11x13, 3 edges per node) for 6 ticks: 0a and 0b of shard 0, 1a and 2a. They form a chain: 0a reaches only 0b, 0b reaches 0a and 1a, 1a reaches 0b and 2a, 2a only 1a (the others fail with SPIKKE_TEST_REPLICA_UNREACHABLE), so what 0a and 2a ask each other goes through both replicas between them. All run in the same tier, in each tier in turn.',
    checks: [
      'Every replica prints "now at tick 6, 6 tick(s) from tick 0" and its tier line, and asked other replicas to pass questions on.',
      'The ends of the chain (0a and 2a) pass nothing on for anyone.',
      'The two in the middle each pass questions on to the other, for the replica behind it.',
      'The files equal the whole network after 6 ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 6,
      shards: [
        {
          quorum: 1,
          replicas: [
            { name: '0a', role: 'cut off', cutOff: ['1a', '2a'] },
            { name: '0b', role: 'relays', cutOff: ['2a'] },
          ],
        },
        { quorum: 1, replicas: [{ name: '1a', role: 'relays', cutOff: ['0a'] }] },
        { quorum: 1, replicas: [{ name: '2a', role: 'cut off', cutOff: ['0a', '0b'] }] },
      ],
    },
  },
  {
    name: 'the_first_result_wins_and_a_slow_replica_takes_it',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      'Runs four replicas of a built-in network (7x11x13, 3 edges per node) for 8 ticks: 0a and 0b of shard 0 (quorum 1), 1a and 2a. 0b waits 400 ms before every tick. All run in the same tier, in each tier in turn.',
    checks: [
      'Every replica prints "now at tick 8" and its tier line.',
      '0a is committed first every tick and takes no result ("0 result(s) taken from other replicas").',
      '0b takes results from others instead of computing every tick.',
      'The files equal the whole network after 8 ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 8,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }, { name: '0b', role: 'slow', delayMs: 400 }] },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'a_quorum_outvotes_a_replica_that_lies',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      'Runs five replicas of a built-in network (7x11x13, 3 edges per node) for 6 ticks: 0a, 0b and 0c of shard 0 with a quorum of 2, then 1a and 2a. From tick 2 on 0c votes for a result it did not compute; 0a and 0b wait 300 ms before every tick so the lie is always told first. All run in the same tier, in each tier in turn.',
    checks: [
      'Every replica prints "now at tick 6" and its tier line; 0a prints "quorum 2 of 3 replica(s)".',
      '0c is told "result of tick 2 is not the committed one" and takes results from the others.',
      'No honest replica is outvoted.',
      'The files equal the whole network after 6 ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 6,
      shards: [
        {
          quorum: 2,
          replicas: [
            { name: '0a', role: 'slow', delayMs: 300 },
            { name: '0b', role: 'slow', delayMs: 300 },
            { name: '0c', role: 'lies', fromTick: 2 },
          ],
        },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'a_lie_is_outvoted_in_every_tier',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      'The same run as `a_quorum_outvotes_a_replica_that_lies` (five replicas, shard 0 of 0a, 0b and 0c with a quorum of 2, 6 ticks, 0c lies from tick 2), with the replicas in different tiers: 0a, 1a and 2a in gpu, 0b in ram and the liar 0c in file.',
    checks: [
      'Every replica prints "now at tick 6" and the tier line of its own tier; 0a prints "quorum 2 of 3 replica(s)".',
      'The liar in the file tier is told "result of tick 2 is not the committed one" and takes results; no honest replica is outvoted.',
      'The files equal the whole network after 6 ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 6,
      shards: [
        {
          quorum: 2,
          replicas: [
            { name: '0a', role: 'slow', delayMs: 300, tier: 'gpu' },
            { name: '0b', role: 'slow', delayMs: 300, tier: 'ram' },
            { name: '0c', role: 'lies', fromTick: 2, tier: 'file' },
          ],
        },
        { quorum: 1, replicas: [{ name: '1a', tier: 'gpu' }] },
        { quorum: 1, replicas: [{ name: '2a', tier: 'gpu' }] },
      ],
    },
  },
  {
    name: 'a_replica_with_a_fault_takes_only_the_blocks_that_differ',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ['gpu'],
    voting: true,
    scenario:
      'Runs five replicas of a built-in network (7x11x13, 3 edges per node) in the gpu tier for 6 ticks: 0a, 0b and 0c of shard 0 with a quorum of 2, then 1a and 2a. 0c flips one bit of what it computed in tick 2; 0a and 0b wait 300 ms before every tick. It is not run in the file tier, where the fault hook flips nothing.',
    checks: [
      'Every replica prints "now at tick 6" and "tier: gpu".',
      '0c is told "result of tick 2 is not the committed one".',
      '0c takes only the digest blocks that differ (its node records) and not the whole result: the bytes it took differ from the size of whole results (it did not take whole results), and the whole size equals the number of results taken times the size of its shard after the header.',
      'The files equal the whole network after 6 ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 6,
      shards: [
        {
          quorum: 2,
          replicas: [
            { name: '0a', role: 'slow', delayMs: 300 },
            { name: '0b', role: 'slow', delayMs: 300 },
            { name: '0c', role: 'fault', fromTick: 2 },
          ],
        },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'a_replica_with_a_fault_takes_only_the_blocks_that_differ_in_ram',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ['ram'],
    voting: true,
    scenario:
      'The run of `a_replica_with_a_fault_takes_only_the_blocks_that_differ` with every replica in the ram tier: five replicas, shard 0 of 0a, 0b and 0c with a quorum of 2, 6 ticks, 0c flips one bit in tick 2. In the ram tier a tick is slower, and an honest replica sometimes falls a tick behind while 0a or 0b and 0c disagree on tick 2: it computes the tick it missed from the log, since nobody holds its result, and votes.',
    checks: [
      'Every replica prints "now at tick 6" and "tier: ram".',
      '0c is told "result of tick 2 is not the committed one".',
      '0c takes only the digest blocks that differ, not whole results, and the whole size equals the number of results taken times the size of its shard after the header.',
      'The files equal the whole network after 6 ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 6,
      shards: [
        {
          quorum: 2,
          replicas: [
            { name: '0a', role: 'slow', delayMs: 300 },
            { name: '0b', role: 'slow', delayMs: 300 },
            { name: '0c', role: 'fault', fromTick: 2 },
          ],
        },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'a_replica_a_tick_behind_catches_up_and_votes',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ['gpu'],
    voting: true,
    scenario:
      'Runs five replicas of a built-in network (7x11x13, 3 edges per node) in the gpu tier for 6 ticks: 0a, 0b and 0c of shard 0 with a quorum of 2, then 1a and 2a. 0c flips one bit in tick 2, 0a waits 300 ms before every tick and 0b 1500 ms, so 0a and 0c commit ticks 0 and 1 without 0b and then need its vote for tick 2. Neither holds the result of the tick 0b fell behind on: 0b computes it from the log (or takes a later result, if one is held) and votes, which commits tick 2. This was a deadlock: 0b waited for a result nobody kept, gave up after 30 s, and the others waited for its vote.',
    checks: [
      'Every replica prints "now at tick 6" and "tier: gpu".',
      '0b caught up without computing every tick in step: it computed at least one tick from the log or took at least one result.',
      'The files equal the whole network after 6 ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 6,
      shards: [
        {
          quorum: 2,
          replicas: [
            { name: '0a', role: 'slow', delayMs: 300 },
            { name: '0b', role: 'slow', delayMs: 1500 },
            { name: '0c', role: 'fault', fromTick: 2 },
          ],
        },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'a_tick_without_a_quorum_is_computed_again',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      'Runs four replicas of a built-in network (7x11x13, 3 edges per node) for 6 ticks with `retries: 1`: 0a and 0b of shard 0 with a quorum of 2, then 1a and 2a. 0b flips one bit of what it computed in tick 2, so no two votes agree. All run in the same tier, in each tier in turn.',
    checks: [
      'In gpu and ram: every replica prints "now at tick 6" and its tier line; 0a and 0b say "agrees on tick 2: computing it again (attempt 2 of 2)" and take no result; the files equal the whole network after 6 ticks.',
      'In file: every replica refuses to start with "doesn\'t fit the RAM budget (…), and the network file sets retries" (a replica keeps the records before the tick to compute it again, and the file tier has no room for them), and every file is unchanged.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 6,
      retries: 1,
      shards: [
        {
          quorum: 2,
          replicas: [{ name: '0a' }, { name: '0b', role: 'fault', fromTick: 2 }],
        },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'without_a_quorum_nothing_is_committed_or_written',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      'Runs four replicas of a built-in network (7x11x13, 3 edges per node) for 5 ticks with a quorum of 1 for the run and 2 for shard 0: 0a and 0b of shard 0, then 1a and 2a. From tick 1 on 0b votes for a result it did not compute, so shard 0 needs both and cannot commit tick 1. All run in the same tier, in each tier in turn.',
    checks: [
      'Every replica prints its tier line and fails with "tick 1 of shard 0 can\'t be committed".',
      'In gpu and ram a replica holds the tick in memory: it says "is at tick 0, as last written" and its file is as it was.',
      'In file the replicas of shard 0 (and any that got as far as tick 1) say the file "is left as the tick under way made it (the file tier), marked "being written"", and it is: status 1 and tick 0; the others say it is at tick 0 and unchanged.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 5,
      shards: [
        {
          quorum: 2,
          replicas: [{ name: '0a' }, { name: '0b', role: 'lies', fromTick: 1 }],
        },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'sync_repairs_a_file_and_a_late_replica_joins_the_run',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      'Runs 0a, 1a and 2a of a built-in network (7x11x13, 3 edges per node, shard 0 with replicas 0a and 0b) for 40 ticks, 100 ms a tick. The file of 0b is left "being written" with its first records lost. All run in the same tier, in each tier in turn (`spikke sync` has no tier).',
    checks: [
      'A run of 0b is refused with "an earlier run was interrupted".',
      '`spikke sync` of the file prints "as 1 replica(s) of its shard voted" and leaves it complete at a tick between 1 and 39.',
      '0b then joins the run under way ("joining a run that is under way, until tick 40") and every replica prints "now at tick 40" and its tier line.',
      'The files equal the whole network after 40 ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 40,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }, { name: '0b', role: 'late' }] },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'a_replica_that_was_away_computes_the_ticks_it_missed_from_the_log',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      'The network file keeps the log of 1000 ticks and writes a checkpoint every 5. 0a, 1a and 2a of a built-in network (7x11x13, 3 edges per node; 0b is the second replica of shard 0) run 30 ticks, 100 ms a tick. 0b, whose file is still at tick 0, is started once the others have passed tick 5. All run in the same tier, in each tier in turn.',
    checks: [
      'Every replica prints "now at tick 30" and its tier line.',
      '0b prints how many ticks it computed from the log, at least 3, each checked against the votes of the others.',
      'The files equal the whole network after 30 ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 30,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }, { name: '0b', role: 'away', fromTick: 5 }] },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'replicas_in_the_file_tier_give_and_take_results',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ['gpu', 'file'],
    voting: true,
    scenario:
      'Runs 0a, 1a and 2a of a hebb network (7x11x13, 3 edges per node; shard 0 has 0a and 0b) for 30 ticks, 100 ms a tick, checkpoint every 5, 0a in the file tier (the others default). When the run is 10 ticks in, further than the log reaches back, 0b is started in the file tier too.',
    checks: [
      'Every replica prints "now at tick 30"; 0a and 0b print "tier: file" and the warning "tick by tick (the file tier)", 1a and 2a "tier: gpu".',
      '0b took results (the whole result, edges too, from the one in the file tier), and the size it prints for whole results is the number taken times the size of its shard after the header.',
      'The files equal the whole network after 30 ticks.',
      'No copy of a result (".result.") is left beside the files.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 30,
      shards: [
        {
          quorum: 1,
          replicas: [
            { name: '0a', tier: 'file' },
            { name: '0b', role: 'late', tier: 'file' },
          ],
        },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'a_replica_in_the_file_tier_that_is_outvoted_checks_its_file_against_the_votes',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ['gpu', 'file'],
    voting: true,
    scenario:
      'Runs five replicas of a built-in network (7x11x13, 3 edges per node) for 6 ticks: 0a, 0b and 0c of shard 0 with a quorum of 2, then 1a and 2a. 0c runs in the file tier (--gpu-budget 6060 --ram-budget 16K) and votes for a result it did not compute from tick 2 on; 0a and 0b wait 300 ms before every tick.',
    checks: [
      'Every replica prints "now at tick 6"; 0c prints "tier: file" and the others "tier: gpu".',
      '0c is told "result of tick 2 is not the committed one" and takes results.',
      'The files equal the whole network after 6 ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 6,
      shards: [
        {
          quorum: 2,
          replicas: [
            { name: '0a', role: 'slow', delayMs: 300 },
            { name: '0b', role: 'slow', delayMs: 300 },
            { name: '0c', role: 'lies', fromTick: 2, tier: 'file' },
          ],
        },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'replicas_in_different_tiers_agree',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      'Runs five replicas of a hebb network (7x11x13, 3 edges per node: edges change every tick, so edge records are voted on too) for 6 ticks: 0a in gpu, 0b in ram and 0c in file with a quorum of 3 for shard 0, and 1a and 2a in gpu.',
    checks: [
      'Every replica prints "now at tick 6, 6 tick(s) from tick 0", its tier line and "0 result(s) taken from other replicas": every one of the 6 ticks was committed by all three votes agreeing.',
      '0a prints "quorum 3 of 3 replica(s)".',
      'The three files of shard 0 are the same bytes, and all files equal the whole network after 6 ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 6,
      shards: [
        {
          quorum: 3,
          replicas: [
            { name: '0a', tier: 'gpu' },
            { name: '0b', tier: 'ram' },
            { name: '0c', tier: 'file' },
          ],
        },
        { quorum: 1, replicas: [{ name: '1a', tier: 'gpu' }] },
        { quorum: 1, replicas: [{ name: '2a', tier: 'gpu' }] },
      ],
    },
  },
  {
    name: 'the_replicas_of_a_run_change_while_it_runs',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ALL,
    voting: true,
    scenario:
      'Starts 0a, 1a and 2a of a built-in network (7x11x13, 3 edges per node) for 40 ticks with a network file that has no 0b, a checkpoint every 5 ticks and a quorum of 1. After the first checkpoint it writes `<network file>.next` (with 0b, a quorum of 2 for shard 0 and `from: 20`) and starts 0b with it. All run in the same tier, in each tier in turn. A race was seen once, in gpu, and not since (the test passed alone): 0b stopped because replica 1a ran with another network file, while the others waited for it.',
    checks: [
      'Every replica prints "now at tick 40" and its tier line.',
      '0a, 1a and 2a print "from tick 20 the run goes on with the network file".',
      '0b prints "quorum 2 of 2 replica(s)" and "joining a run that is under way, until tick 40".',
      'The files equal the whole network after 40 ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 40,
      manifestChangeAt: 20,
      shards: [
        { quorum: 2, replicas: [{ name: '0a' }, { name: '0b', role: 'late', fromTick: 20 }] },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'a_slow_shard_is_told_to_shrink_and_the_others_that_they_wait',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ['gpu'],
    voting: false,
    scenario:
      'Runs three replicas, one per shard, of a built-in network (7x11x13, 3 edges per node) for 30 ticks. 1a is a slow machine: it waits 150 ms before it computes each tick (SPIKKE_TEST_REPLICA_DELAY_MS). Every replica judges the balance of the run from its last 10 ticks (SPIKKE_TEST_BALANCE_WINDOW), not from the 100 of a real run.',
    checks: [
      'Every replica prints "now at tick 30, 30 tick(s) from tick 0" and "tier: gpu".',
      '1a warns that "shard 1 holds the network back", with a size for each of the three shards: they add up to the 1001 nodes of the space, and shard 1 gets fewer than the 334 it has.',
      '0a and 2a warn that their shard "waited for the other shards", each with sizes of its own estimate that add up to 1001 and shrink shard 1; neither says that its shard holds the network back.',
      'No replica says that it is slower than its group: no shard has a second replica.',
      'The files equal the whole network after 30 ticks, with the same digest: the diagnosis only reads the clock.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 30,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }] },
        { quorum: 1, replicas: [{ name: '1a', role: 'slow', delayMs: 150 }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'a_replica_slower_than_its_group_is_told_so',
    group: 'Replicas',
    mode: 'replicas',
    tiers: ['gpu'],
    voting: true,
    scenario:
      'Runs four replicas of a built-in network (7x11x13, 3 edges per node) for 30 ticks, twice: 0a and 0b of shard 0, 1a and 2a. 0b is a slow machine (150 ms before each tick), and every replica judges from its last 10 ticks. First with a quorum of 2 for shard 0, which waits for 0b in every tick; then with a quorum of 1, which commits every tick of shard 0 without it.',
    checks: [
      'Every replica prints "now at tick 30" and "tier: gpu".',
      '0b warns that "replica 0b is slower than the other replicas of shard 0", at least twice: when it first holds and after the closing summary. With a quorum of 2 it compares times ("its ticks take … theirs …"); with a quorum of 1 it counts the ticks "committed without it".',
      'No other replica says "slower".',
      'With a quorum of 2, 0a and 0b both warn that shard 0 holds the network back, each with its own time ("replica 0a itself votes after …"), which shows that one machine is slow and not the shard too large.',
      'The files equal the whole network after 30 ticks, both times.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 30,
      shards: [
        { quorum: 2, replicas: [{ name: '0a' }, { name: '0b', role: 'slow', delayMs: 150 }] },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'the_monitor_shows_a_run_of_one_process',
    group: 'Monitor',
    mode: 'monitor',
    tiers: ['gpu'],
    voting: false,
    scenario:
      'Starts a monitor over an echo network (7x11x13, 3 edges per node, network b7) and its three shards, then runs the whole file for 8000 ticks (about ten seconds) and asks the monitor while it runs. Afterwards runs the three shards together for 4000 ticks.',
    checks: [
      'The file is listed as "state":"computing", "running":true, "tier":"gpu" and "end":8000.',
      'Node records of three nodes show the same tick, the edges are those of the file, and the outputs of nodes 0, 1 and 2 are one apart and equal 1 + coordinate 0 + 1000 · tick (a request before the first output is 404).',
      'The traffic is 200, and the events hold "the run started at tick".',
      'After the run the file is not running, at "tick":8000, and the kept events hold "writing the file at tick 8000".',
      'A request for events after 100000 with wait=1 comes back empty after at least 900 ms.',
      'With three shards run together every one is listed running with "shardCount":3 and answers for its own file.',
    ],
    picture: 'monitor',
    detail: {
      kind: 'monitor',
      machines: 1,
      files: ['b7.whole.bin', 'b7.part0.bin', 'b7.part1.bin', 'b7.part2.bin'],
      run: 'one process',
    },
  },
  {
    name: 'monitor_serves_the_page_and_the_bytes_of_a_file',
    group: 'Monitor',
    mode: 'monitor',
    tiers: ['gpu'],
    voting: false,
    scenario:
      'Creates a 7x11x13 graph with 3 edges per node (printing "tier: gpu"), starts `spikke monitor` over it and asks it for the page, the file list and byte ranges over HTTP.',
    checks: [
      'The token is 32 characters.',
      'The page at / (no token) is 200 and holds "<!doctype html>".',
      'The list at /api/replicas names g.bin with sizes [7,11,13] and 3 edges per node.',
      'The byte ranges of the nodes (the last one) and of the edges (2 from the 8th) equal those of the file.',
      'Requests with no token or a wrong one are 401.',
      'The file is unchanged: the monitor only reads.',
    ],
    picture: 'monitor',
    detail: { kind: 'monitor', machines: 1, files: ['g.bin'], run: 'none' },
  },
  {
    name: 'monitor_does_not_keep_a_run_off_the_file',
    group: 'Monitor',
    mode: 'monitor',
    tiers: ['gpu'],
    voting: false,
    scenario:
      'Creates a 7x11x13 graph, starts a monitor over it and lists it, then runs a tick in place over it while the monitor is up.',
    checks: [
      'The monitor answers 200 for the list.',
      'The run succeeds ("nodes processed"): the monitor holds no lock between requests.',
      'The monitor then reads the first node as [0, 1]: what the run wrote.',
    ],
    picture: 'monitor',
    detail: { kind: 'monitor', machines: 1, files: ['g.bin'], run: 'one process' },
  },
  {
    name: 'two_monitors_show_each_other_the_parts_of_a_network',
    group: 'Monitor',
    mode: 'monitor',
    tiers: ['gpu'],
    voting: false,
    scenario:
      'Creates the two shards (0/2 and 1/2) of a 7x11x13 network c0ffee, makes two key pairs and starts two monitors, a over part 0 and b over part 1, each listing the other in its peers file and listening on its own address.',
    checks: [
      'Creating each part prints "tier: gpu".',
      'Either monitor lists both parts, each under its machine, with the network 0000000000c0ffee, first node 500 and 2 shards.',
      'Neither machine is "reachable":false and both public keys are listed.',
      'Monitor a serves the last node of the part on b (machine=b), and its own part (machine=a); part 1 without a machine is 404.',
      'With b gone, a lists only part 0, says b is not reachable, and answers the bytes of part 1 with 502.',
    ],
    picture: 'monitor',
    detail: { kind: 'monitor', machines: 2, files: ['part0.bin', 'part1.bin'], run: 'none' },
  },
  {
    name: 'a_monitor_without_the_listed_key_is_shown_nothing',
    group: 'Monitor',
    mode: 'monitor',
    tiers: ['gpu'],
    voting: false,
    scenario:
      "Monitor a holds a 10 node graph and lists only the key of b. Monitor c, which knows a's address and real key, asks it.",
    checks: [
      'Creating the graph prints "tier: gpu".',
      'c lists no file: the list is [].',
      'c\'s machines say "does not list this machine\'s key".',
    ],
    picture: 'monitor',
    detail: { kind: 'monitor', machines: 2, files: ['g.bin'], run: 'none' },
  },
  {
    name: 'what_a_run_kept_is_shown_for_a_file_that_was_moved',
    group: 'Monitor',
    mode: 'monitor',
    tiers: ['gpu'],
    voting: false,
    scenario:
      'Creates a 7x11x13 graph with 3 edges per node (network c9d1e5) and runs 2 ticks. Moves and renames it into another folder (renamed.bin), starts a monitor over it and asks for its events. Runs 3 more ticks of the moved file, asks again, and then asks for a copy of it.',
    checks: [
      'Both runs of the file print "tier: gpu".',
      'The events of the moved file hold "the run started at tick 0" and "at tick 2": the history is the file\'s, found again by what it is on disk, not by its path.',
      'The next run of the moved file prints "now at tick 5" and takes up the history: the events hold both "the run started at tick 0" and "the run started at tick 2".',
      'A copy of the file is another file: its events are "events":[].',
    ],
    picture: 'monitor',
    detail: { kind: 'monitor', machines: 1, files: ['renamed.bin', 'copy.bin'], run: 'none' },
  },
  {
    name: 'the_monitor_shows_a_replica_while_it_runs',
    group: 'Monitor',
    mode: 'monitor',
    tiers: ['gpu'],
    voting: false,
    scenario:
      'Creates a still network (7x11x13, 3 edges per node, one replica per shard), starts a monitor over the files of 0a and 1a, then runs 0a, 1a and 2a for 40 ticks, 150 ms a tick, and asks the monitor while they run.',
    checks: [
      'Before the run both files are listed as not running.',
      'During it both are "running":true, named f7.0a.bin with sizes [7,11,13], "tier":"gpu" and "replica":"0a", and not "held by" anything else.',
      'The traffic has 30 seconds and names 1a and 2a but not 0a; the minutes history starts with {"minutes":[.',
      'The events hold a "run" event with "until tick 40", and none after number 100000.',
      'The records between two ticks: three nodes have the same tick count, the edges are those of the file, the last node has one inbox value and the last two nodes have 8 bytes of outputs.',
      'A request for 99999999 nodes is 400.',
      'After the run the list shows tick 40 and not running; the files equal the whole network after 40 ticks.',
    ],
    picture: 'monitor',
    detail: { kind: 'monitor', machines: 1, files: ['f7.0a.bin', 'f7.1a.bin'], run: 'replicas' },
  },
  {
    name: 'monitor_refuses_a_port_in_use',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario: 'Starts `spikke monitor --port` on a port the test already listens on.',
    checks: ['It fails with "listening on 127.0.0.1:<port>".'],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke monitor --port PORT (in use)',
      message: 'listening on 127.0.0.1:PORT',
    },
  },
  {
    name: 'monitor_refuses_bad_link_setups',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      'Makes a key pair, tries to make it again, then starts a monitor with a peers file that lists its own key, a peers file with a short key, and an identity file that does not exist.',
    checks: [
      '`key new` over an existing key fails with "creating".',
      'The monitor fails with "lists this machine\'s own key", "peers: line 1: a public key is" and "missing.key".',
    ],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke monitor --identity a.key --peers peers',
      message: "lists this machine's own key",
    },
  },
  {
    name: 'refuses_bad_space',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      'Tries to create a graph with 3 edges per node in six bad spaces: 7x0, 70000, 65 sizes of 2, 64 sizes of 2, 65536x65536x65536x65536 and 7*11.',
    checks: [
      'The sizes 0 and 70000 fail with "outside 1..=65536".',
      '65 sizes fail with "63 dimensions".',
      '64 sizes of 2 and 4 sizes of 65536 fail with "2^64 nodes or more".',
      '7*11 fails with "joined by \'x\'".',
      'No run leaves a file.',
    ],
    picture: 'refusal',
    detail: { kind: 'refusal', command: 'spikke 7x0 3 g.bin', message: 'outside 1..=65536' },
  },
  {
    name: 'unknown_adapter_creates_nothing',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario: 'Creates a 10 node graph with 2 edges per node with --adapter no-such-gpu-xyz.',
    checks: ['It fails with \'no adapter matches "no-such-gpu-xyz"\'.', 'No file is created.'],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke 10 2 g.bin --adapter no-such-gpu-xyz',
      message: 'no adapter matches "no-such-gpu-xyz"',
    },
  },
  {
    name: 'a_network_file_whose_sizes_do_not_add_up_is_refused',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      'A network file of a 7x11x13 space (1001 nodes) whose `shards` gives two shards 600 and 300 nodes, and `spikke create net.yaml`.',
    checks: [
      'It fails with "the shards hold 900 nodes and the space has 1001", after the file\'s name and "line 3", the line of `shards`.',
      'No file is created: the folder holds only the network file.',
    ],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke create net.yaml (shards of 600 and 300 nodes)',
      message: 'the shards hold 900 nodes and the space has 1001',
    },
  },
  {
    name: 'refuses_existing_out',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario: 'Creates a 7x11x13 graph, then asks to create a 10 node graph at the same path.',
    checks: [
      'The second run fails with "exists".',
      'The existing file is unchanged, byte for byte.',
    ],
    picture: 'refusal',
    detail: { kind: 'refusal', command: 'spikke 10 2 a.bin (a.bin exists)', message: 'exists' },
  },
  {
    name: 'refuses_out_in_missing_folder',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario: 'Creates a 7x11x13 graph at a path whose folder does not exist.',
    checks: ['It fails with "doesn\'t exist".', 'The folder is not created.'],
    picture: 'refusal',
    detail: { kind: 'refusal', command: 'spikke 7x11x13 3 nope/a.bin', message: "doesn't exist" },
  },
  {
    name: 'refuses_new_out_without_disk_space',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      'Creates a graph of 1000 nodes with 3 edges per node while the free disk space is set to 10 bytes (SPIKKE_TEST_FREE_DISK_BYTES).',
    checks: ['It fails with "free on its disk".', 'No file is created.'],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke 1000 3 n.bin (10 bytes free)',
      message: 'free on its disk',
    },
  },
  {
    name: 'refuses_damaged_files',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      'Runs a tick over nine damaged copies of a 7x11x13 graph: one byte short, a version byte of 1, a first dimension of 8 (a space of 1144 nodes), a magic of NOTSPIKE, the status flag set to "being written", a file of version 7 (without the edgeTarget section), a file of version 8 (its channels where version 9 keeps the first node), a whole network that says it starts at node 1, and an edgeTarget length off by one.',
    checks: [
      'The runs fail with "truncated or damaged", "unsupported graph file version 1", "its dimensions don\'t make a space of 1001 nodes", "not a spikke graph file", "interrupted while writing this file", "unsupported graph file version 7", "unsupported graph file version 8", "1001 nodes from node 1" and "the edgeTarget section is 62071 bytes".',
      'Every damaged file is left byte for byte as it was.',
    ],
    picture: 'refusal',
    detail: { kind: 'refusal', command: 'spikke g.bin (damaged)', message: 'truncated or damaged' },
  },
  {
    name: 'refuses_a_file_whose_lists_are_damaged',
    group: 'Refusals',
    mode: 'refusal',
    tiers: ALL,
    tierUnchecked: ALL,
    voting: false,
    scenario:
      "Creates a 7x11x13 graph with 3 edges per node and damages its edgeTarget section in two ways, one at a time: the head of node 0's list points at the byte just past the end of the section (62070); or the first entry of that list gets a source at coordinate 7 of a dimension of size 7, whole in its links but with a source outside the space. Runs a tick of each with the budgets of each tier.",
    checks: [
      'Each run fails with "its edgeTarget section is damaged" before it prints a tier line: the lists are read before the run is planned.',
      'The first names "the list of node 0 has a link to byte 62070"; the second "the entry at byte B, in the list of node 0, has a source outside the space", B the entry\'s byte.',
      'The file is left byte for byte as it was.',
    ],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke g.bin (lists damaged)',
      message: 'its edgeTarget section is damaged',
    },
  },
  {
    name: 'lists_past_the_ram_budget_are_refused_before_they_are_read',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      "Makes the three shards of a 7x11x13 still network with 3 edges per node (network c9, replicas 0a, 1a, 2a) and lengthens shard 0's file so its header says its edgeTarget section is about 256 MiB (the heads of 333 nodes and whole 18-byte entries; the rest a sparse hole, its free pointer still the old length, so a read would find the section damaged). Runs a tick of it alone, of the three shards together and of it as replica 0a, each with --ram-budget 16M, the budgets given as they are.",
    checks: [
      'The file alone is refused with "the edgeTarget section, room for it to double and what a barrier holds of it, kept in RAM for the run, need N bytes of host memory, more than the RAM budget of 16777216 (pass --ram-budget, or split the network into shards with --shard)", N the lists\' reserve for a run of one process: the section, its room and what a barrier holds (the section and its room twice on shared memory).',
      'The shards together are refused with "the edgeTarget sections of the parts, room for them to double and what a barrier holds of them, kept in RAM for the run, need N bytes, more than the budget of 16777216 (pass --ram-budget)", N the three reserves together; the replica with the message that names the batches of the last 4 ticks (the network file\'s log), N a replica\'s reserve.',
      'None of the three says the section is damaged: the refusal came from the header, before the section was read. Every file is unchanged.',
    ],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke c9.0a.bin --ram-budget 16M',
      message: 'kept in RAM for the run',
    },
  },
  {
    name: 'create_refuses_lists_past_the_ram_budget_before_any_gpu_work',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      'Creates a whole 7x11x13 still network with 3 edges per node, whose edgeTarget section is known before any GPU work: the heads of its 1001 nodes and an 18-byte entry for each of its 3003 edges, 62 070 bytes. First with --ram-budget 62069, then with --ram-budget 200000, the budgets given as they are, then runs a tick of it with the second.',
    checks: [
      'The first is refused with "the edgeTarget section of the new file, built in RAM, needs 62070 bytes of host memory, more than the RAM budget of 62069 (pass --ram-budget, or split the network into shards with --shard)", before a plan is printed, and no file is written.',
      'The second creates the file, whose section is 62 070 bytes, and warns that a run of it keeps more for its incoming lists than the RAM budget of 200.0 KB.',
      "The tick is refused with the run's message, naming the lists' reserve for a run of one process.",
    ],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke 7x11x13 3 g.bin --ram-budget 62069',
      message: 'built in RAM, needs 62070 bytes',
    },
  },
  {
    name: 'refuses_low_disk_unless_allowed',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      "Runs a tick in place over a 7x11x13 graph with 3 edges per node while the free disk space is set to 10 bytes, to the file's length, to one byte short of what it may take (its length, its edgeTarget section again for the room, and an 18-byte entry for each of its 3003 edges that one barrier past the room may append) and to exactly that; then again with 10 bytes and --allow-low-disk. Then makes the two shards of the network and runs a tick of them together with the free space set to the longer part's length.",
    checks: [
      'With 10 bytes it fails and names "--allow-low-disk" and "free to be overwritten safely", and the file is unchanged.',
      'With the file\'s length, or one byte short of what it may take, it fails too, saying it needs that much free "to be overwritten safely, its incoming lists (edgeTarget) grown"; with exactly that much the run overwrites the file.',
      'With the option the run overwrites the file, prints the overwrite warning and warns that "disk may also fill up".',
      'The parts together are refused the same way on their lengths alone.',
    ],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke g.bin (10 bytes free)',
      message: 'free to be overwritten safely',
    },
  },
  {
    name: 'refuses_read_only_file',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      'Makes a 7x11x13 graph read-only (mode 0444) and runs a tick over it. The test returns early when the permissions do not stop writes (running as root).',
    checks: ['It fails with "opening " and "g.bin: Permission denied".', 'The file is unchanged.'],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke g.bin (mode 0444)',
      message: 'g.bin: Permission denied',
    },
  },
  {
    name: 'refuses_file_in_use_by_another_run',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      'Holds the exclusive advisory lock of a 7x11x13 graph from the test, then runs spikke on it twice: in the default tier and with the file tier budgets. After releasing the lock it runs it again.',
    checks: [
      'Both runs fail with "g.bin is in use by another spikke run" and leave the file unchanged.',
      'Once the lock is released the run overwrites the file.',
    ],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke g.bin (locked)',
      message: 'g.bin is in use by another spikke run',
    },
  },
  {
    name: 'refuses_directory_as_path',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario: 'Runs spikke on a folder.',
    checks: ['It fails with "graphs: Is a directory".'],
    picture: 'refusal',
    detail: { kind: 'refusal', command: 'spikke graphs/', message: 'graphs: Is a directory' },
  },
  {
    name: 'refuses_set_up_files_that_set_nothing_up_and_set_up_of_an_existing_file',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      'Creates a 7x11x13 graph with 3 edges per node with three bad set-up files (one with no functions, one that does not compile, one that is missing), then creates one with a good set-up file and runs it again with --setup.',
    checks: [
      'The files fail with "a set-up file declares", "broken.wesl" and "reading set-up", and no file is left behind.',
      'A good set-up file creates the graph ("nodes created").',
      'Running the existing file with --setup fails with "--setup only applies when creating".',
    ],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke 7x11x13 3 g.bin --setup empty.wesl',
      message: 'a set-up file declares',
    },
  },
  {
    name: 'a_file_runs_only_with_the_model_that_created_it',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      'Creates a 7x11x13 graph with the test model, then runs it with the ring model and with the built-in model.',
    checks: [
      'The ring model fails with "was created with the model".',
      'The built-in model fails with "pass its file with --model".',
      'The file is unchanged.',
    ],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke g.bin --model ring.wesl',
      message: 'was created with the model',
    },
  },
  {
    name: 'refuses_models_that_cannot_run',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      'Creates a 10 node graph with 2 edges per node with three bad models: a missing file, one that does not compile, and the test model with CHANNELS set to 17.',
    checks: [
      'The runs fail with "reading model", "doesn\'t compile" and "CHANNELS is 17".',
      'No file is created.',
    ],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke 10 2 g.bin --model wide.wesl',
      message: 'CHANNELS is 17',
    },
  },
  {
    name: 'zero_ticks_are_refused_and_change_nothing',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      'Asks for --ticks 0 of a ring network (7x11x13, 3 edges per node), whole and as its three shards together, with the budget options of each tier. The tier options only check that they do not change the refusal: nothing here is tier-specific.',
    checks: [
      'Every run fails with "--ticks must be a whole number of at least 1, got \'0\'".',
      'No run prints a plan line ("tier: "): it is refused when the command line is read.',
      'Every file keeps its bytes.',
    ],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke g.bin --ticks 0',
      message: "--ticks must be a whole number of at least 1, got '0'",
    },
  },
  {
    name: 'a_replica_without_its_file_is_told_to_create_it',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      'A network file lists replicas 0a, 1a and 2a of a built-in 7x11x13 network, and no shard file exists yet. Runs `spikke run net.yaml --shard 1` and `spikke sync net.yaml --shard 1`, then the command the message gives.',
    checks: [
      'Both fail with "net.1of3.bin is not there" and "spikke create …/net.yaml --replica 1a", and make no file.',
      'That create command prints "shard 1/3: nodes 333..667 of 1001" and makes net.1of3.bin.',
    ],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke run net.yaml --shard 1 (before create)',
      message: 'net.1of3.bin is not there … spikke create net.yaml --replica 1a',
    },
  },
  {
    name: 'a_shard_file_of_another_split_is_refused_by_its_replica',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      'A network file gives the shards of network fe (7x11x13, 3 edges per node, the still model) 600, 300 and 101 nodes. The file replica 0a would run, net.0of3.bin, is made with flags as shard 0/3 of the same network: 333 nodes. Runs `spikke run net.yaml --shard 0` and `spikke sync net.yaml --shard 0`.',
    checks: [
      'Both fail with "holds nodes 0..333", "gives shard 0 the nodes 0..600" and "another split of the network".',
      'The file is unchanged, byte for byte.',
    ],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke run net.yaml --shard 0 (a file of 333 nodes, a shard of 600)',
      message: 'holds nodes 0..333 and the network file gives shard 0 the nodes 0..600',
    },
  },
  {
    name: 'a_replica_is_refused_what_is_not_its_shard_or_its_run',
    group: 'Refusals',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      'Makes a built-in network of three shards (one replica each, a network file, keys) and a second network. Starts replicas with the wrong file or key, and runs `spikke sync` with no run under way (SPIKKE_TEST_GIVE_UP_MS 300).',
    checks: [
      'The file of shard 1 with the key of 0a, and the whole network\'s file with it, are refused with "a replica of shard 0/3".',
      'A key the network file does not list is refused with "lists no replica with the key".',
      'A file of another network is refused with "is of network".',
      '`spikke sync` with nobody running fails with "A sync needs a run of the shard\'s replicas under way" and writes nothing.',
    ],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke run net.yaml 1a.bin --identity 0a.key',
      message: 'a replica of shard 0/3',
    },
  },
  {
    name: 'the_test_client_reads_chunked_answers_of_the_monitor',
    group: 'Test helpers',
    mode: 'helper',
    tiers: [],
    voting: false,
    scenario:
      'Does not run the binary: it feeds the test client\'s `dechunk` an HTTP chunked body in three chunks, the middle one with a ";ext=1" extension, and an empty chunked body.',
    checks: [
      'The chunks put back together are {"minutes":[]}.',
      'A body of only the last chunk is empty.',
    ],
    picture: 'monitor',
    detail: { kind: 'monitor', machines: 1, files: [], run: 'none' },
  },
  {
    name: 'the_socket_takes_signals_and_sends_outputs_while_a_network_runs',
    group: 'Live socket',
    mode: 'shards together',
    tiers: ALL,
    voting: false,
    scenario:
      'Writes a network file of 7x11x13 with 3 edges per node in three shards, of the tally model (a node outputs the sum of all it received), with inputs [0..4, 990], outputs [990, 1, 500] and socket 127.0.0.1:0, creates its shards and runs it with run NETWORK for 100000000 ticks in each tier, then connects a WebSocket client to the address it prints and sends a signal to node 500 and signals of 7 to node 990 and 5 and 2 to node 1. The run is killed when the checks are done.',
    checks: [
      'Every part prints a plan line with the tier, before the socket takes clients.',
      'The hello names 1 channel, the inputs [[0, 4], [990, 991]] and the outputs [[990, 991], [1, 2], [500, 501]].',
      'The signal to node 500 is answered with an error that has "node 500 is not one of the inputs".',
      'Every frame of outputs has a higher tick than the one before, and its outputs are [0, 0, 0] until the signals are read and [7, 7, 0] from then on, within 60 seconds.',
    ],
    picture: 'shards',
    detail: {
      kind: 'shards',
      space: '7x11x13',
      edges: 3,
      parts: 3,
      ticks: 100000000,
      together: true,
    },
  },
  {
    name: 'a_network_file_without_replicas_runs_every_shard_in_one_process',
    group: 'Live socket',
    mode: 'shards together',
    tiers: ['gpu'],
    tierUnchecked: ['gpu'],
    voting: false,
    scenario:
      'Writes a network file of a ring network of 7x11x13 with 3 edges per node in three shards and no replicas, creates its shards, copies them, runs the file with run NETWORK for 3 ticks and the copies together with spikke PATH… for 3 ticks. Then does the same with a network file of one shard and its one file.',
    checks: [
      'run NETWORK prints "now at tick 3" and no socket line.',
      'Each shard file equals its copy run together, byte for byte.',
      'The file of a network of one shard equals its copy run alone.',
    ],
    picture: 'shards',
    detail: {
      kind: 'shards',
      space: '7x11x13',
      edges: 3,
      parts: 3,
      ticks: 3,
      together: true,
    },
  },
  {
    name: 'a_run_of_one_process_refuses_what_it_cannot_do',
    group: 'Live socket',
    mode: 'refusal',
    tiers: [],
    voting: false,
    scenario:
      'Writes a network file of 7x11x13 in three shards without replicas, with outputs 0..10 and a socket on a port the test holds. Runs it before its shards exist, then creates them and runs it with --shard 0, --replica a and --listen 127.0.0.1:1, and without them.',
    checks: [
      'Before the shards exist: "is not there: it is the file of shard 0".',
      'With each flag a replica takes: "lists no replicas, so it runs every shard".',
      'On the taken port: "listening on ws://127.0.0.1:PORT", and no tick runs ("done:" is not printed).',
    ],
    picture: 'refusal',
    detail: {
      kind: 'refusal',
      command: 'spikke run net.yaml --ticks 1',
      message: 'listening on ws://127.0.0.1:PORT',
    },
  },
  {
    name: 'a_delay_waits_before_every_tick_and_changes_no_result',
    group: 'Delay',
    mode: 'one file',
    tiers: ALL,
    voting: false,
    scenario:
      'Runs 3 ticks in place over a 7x11x13 graph with 3 edges per node with --delay 400 in each tier, and 3 ticks over a copy of the file without a delay.',
    checks: [
      'The run with the delay prints its tier line and "now at tick 3," and takes at least 1200 ms: it waits before every tick, the first too.',
      'Its file equals the copy run without a delay, byte for byte: the wait changes no result.',
    ],
    picture: 'tiers',
    detail: { kind: 'tiers', space: '7x11x13', edges: 3, ticks: 3 },
  },
  {
    name: 'a_network_file_says_the_delay_and_the_flag_wins',
    group: 'Delay',
    mode: 'shards together',
    tiers: ['gpu'],
    tierUnchecked: ['gpu'],
    voting: false,
    scenario:
      'Writes a network file of a ring network of 7x11x13 with 3 edges per node in three shards, without replicas and with delay: 400, creates its shards and runs it with run NETWORK for 3 ticks; then runs the created shards again with --delay 800. Copies of the shards run together for 3 ticks without a delay. A second file says delay: soon.',
    checks: [
      'The run of the file takes at least 1200 ms (three waits of its 400 ms), and the run with --delay 800 at least 2400 ms: the flag wins over the file.',
      'After each run every shard file equals its copy run without a delay, byte for byte.',
      'The file with delay: soon is refused with "line 3" and "delay".',
    ],
    picture: 'shards',
    detail: {
      kind: 'shards',
      space: '7x11x13',
      edges: 3,
      parts: 3,
      ticks: 3,
      together: true,
    },
  },
  {
    name: 'a_signal_sent_in_the_wait_is_read_by_the_tick_that_follows',
    group: 'Delay',
    mode: 'shards together',
    tiers: ALL,
    voting: false,
    scenario:
      'Writes a network file of 7x11x13 with 3 edges per node in three shards, of the tally model (a node outputs the sum of all it received), with inputs 0..4, outputs [1, 2], socket 127.0.0.1:0 and delay: 2000, creates its shards and runs it with run NETWORK for 2 ticks in each tier. A WebSocket client connects in the wait before the first tick and sends 7 to node 1; on the outputs of the first tick it sends 5 to node 2 and 1 to node 1.',
    checks: [
      'Every part prints a plan line with the tier, and the hello says tick 0: the client is there before the first tick.',
      'The first frame is tick 1 with the outputs [7, 0]: the signal sent in the wait before the first tick was read by it.',
      'The second frame is tick 2 with the outputs [8, 5]: what the client answered to the first tick was read by the second.',
      'The run ends successfully.',
    ],
    picture: 'shards',
    detail: {
      kind: 'shards',
      space: '7x11x13',
      edges: 3,
      parts: 3,
      ticks: 2,
      together: true,
    },
  },
  {
    name: 'the_monitor_shows_the_records_of_a_run_that_waits',
    group: 'Delay',
    mode: 'monitor',
    tiers: ['gpu'],
    tierUnchecked: ['gpu'],
    voting: false,
    scenario:
      'Starts a monitor over a still network (7x11x13, 3 edges per node), then runs the file for 2 ticks with --delay 60000 and asks the monitor in the wait before the first tick. The run is killed when the checks are done.',
    checks: [
      'The file is listed as "state":"computing" and "running":true at "tick":0.',
      'The node records of nodes 0, 1 and 2 are answered with 200 and are those of the file as created: a run that waits shows its records as between two ticks.',
    ],
    picture: 'monitor',
    detail: {
      kind: 'monitor',
      machines: 1,
      files: ['g.bin'],
      run: 'one process',
    },
  },
  {
    name: 'ctrl_c_ends_the_wait_before_a_tick',
    group: 'Delay',
    mode: 'one file',
    tiers: ['gpu'],
    tierUnchecked: ['gpu'],
    voting: false,
    scenario:
      'Runs 5 ticks in place over a 7x11x13 graph with 3 edges per node with --delay 60000, and sends the run a real SIGINT in the wait before its first tick (when a monitor lists it as computing).',
    checks: [
      'The run ends within 30 seconds: the Ctrl-C ended the wait of a minute.',
      'It prints "stopped by Ctrl-C after 1 of 5 ticks" and "now at tick 1,": the tick the wait was before ran, and the run ended with it.',
      'The file is complete and every node counts 1 tick.',
    ],
    picture: 'interrupt',
    detail: {
      kind: 'interrupt',
      target: 'run in place',
      presses: 1,
      ticks: 5,
      outcome: 'ends at a tick',
      stops: [{ tier: 'gpu', step: 0, chunks: 1 }],
    },
  },
  {
    name: 'a_network_files_delay_paces_its_replicas',
    group: 'Delay',
    mode: 'replicas',
    tiers: ['gpu'],
    tierUnchecked: ['gpu'],
    voting: false,
    scenario:
      'Runs 0a, 1a and 2a of a built-in network (7x11x13, 3 edges per node), one replica per shard, for 4 ticks from a network file that says delay: 300. None starts before all are up.',
    checks: [
      'Each replica ends successfully with "now at tick 4".',
      'The run takes at least 1200 ms: every replica waits 300 ms before each of its four ticks.',
      'The files equal the whole network run for 4 ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 4,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }] },
        { quorum: 1, replicas: [{ name: '1a' }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
  {
    name: 'replicas_that_wait_show_their_records_and_stop_at_a_ctrl_c',
    group: 'Delay',
    mode: 'replicas',
    tiers: ['gpu'],
    tierUnchecked: ['gpu'],
    voting: false,
    scenario:
      'Starts a monitor over the shard files of a still network (7x11x13, 3 edges per node), then runs 0a, 1a and 2a, one replica per shard, for 5 ticks from a network file that says delay: 60000. When the monitor lists all three as computing (in the wait before their first tick) the test asks it for the records of 0a and sends 1a a real SIGINT.',
    checks: [
      'The node records of nodes 0, 1 and 2 of 0a are answered with 200 and are those of its file: a replica that waits shows its records.',
      'All three end within 30 seconds, successfully, with "(stopped by Ctrl-C on a replica)": the stop ended the wait of a minute of every replica.',
      'They stopped at the same tick, from 1 to 4, and the files equal the whole network run for that many ticks.',
    ],
    picture: 'votes',
    detail: {
      kind: 'votes',
      space: '7x11x13',
      edges: 3,
      ticks: 5,
      shards: [
        { quorum: 1, replicas: [{ name: '0a' }] },
        { quorum: 1, replicas: [{ name: '1a', role: 'stopped', fromTick: 0 }] },
        { quorum: 1, replicas: [{ name: '2a' }] },
      ],
    },
  },
];
