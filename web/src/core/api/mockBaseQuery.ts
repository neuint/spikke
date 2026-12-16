import type { BaseQueryFn } from '@reduxjs/toolkit/query';

// Stands in for `spikke monitor`: the same requests, answered with generated data.
// Core must not import from other layers, so the few record sizes it needs are repeated here.
const NODE_BYTES = 17;
// A synapse: version byte, a u16 of its target for each dimension of the space, 5 info bytes.
const EDGE_INFO_BYTES = 5;

type MockReplica = {
  name: string;
  machine: string;
  network: string;
  shard: number;
  shardCount: number;
  firstNode: number;
  nodeCount: number;
  file: string;
  tier: string;
  adapter: string;
  tick: number;
  state: string;
  running: boolean;
  sizes: number[];
  edgesPerNode: number;
  channels: number;
  error: string | null;
};

// Three machines, as the monitor on `fra` sees them: itself, a peer that answers and one that
// doesn't. They hold a running network in two parts of different sizes (600 and 300 neurons, as
// a network file's `shards` gives them), a network in three parts of which the middle one is on
// the machine that doesn't answer, and a whole network in one file.
const MACHINES = [
  { name: 'fra', address: '', key: `ed25519:${'3fa9c2'.repeat(10)}0b17`, local: true },
  { name: 'iad', address: 'iad.example.net:7701', key: `ed25519:${'71d0e4'.repeat(10)}9c2e` },
  {
    name: 'sgp',
    address: 'sgp.example.net:7701',
    key: `ed25519:${'b8425a'.repeat(10)}66f0`,
    error: 'sgp.example.net:7701: connection refused',
  },
].map(machine => ({
  local: false,
  error: null,
  ...machine,
  reachable: !('error' in machine),
}));

const RUNNING = {
  network: '000000000000a11c',
  shardCount: 2,
  adapter: 'example GPU',
  tick: 18233,
  running: true,
  // Six dimensions: three drawn, three turned into view or sliced.
  sizes: [5, 5, 3, 3, 2, 2],
  edgesPerNode: 3,
  channels: 1,
  error: null,
};

const STORED = {
  tier: '',
  adapter: '',
  tick: 0,
  state: 'not_running',
  running: false,
  channels: 1,
  error: null,
};

const REPLICAS: MockReplica[] = [
  {
    ...RUNNING,
    name: '0a',
    machine: 'fra',
    shard: 0,
    firstNode: 0,
    nodeCount: 600,
    file: 'net.0of2.bin',
    tier: 'gpu',
    state: 'computing',
  },
  {
    ...RUNNING,
    name: '1a',
    machine: 'iad',
    shard: 1,
    firstNode: 600,
    nodeCount: 300,
    file: 'net.1of2.bin',
    tier: 'file',
    state: 'at_barrier',
  },
  {
    ...STORED,
    name: 'cortex.0of3.bin',
    machine: 'fra',
    network: '0000000000c027e8',
    shard: 0,
    shardCount: 3,
    firstNode: 0,
    nodeCount: 128,
    file: 'cortex.0of3.bin',
    sizes: [8, 8, 6],
    edgesPerNode: 3,
  },
  {
    ...STORED,
    name: 'cortex.2of3.bin',
    machine: 'iad',
    network: '0000000000c027e8',
    shard: 2,
    shardCount: 3,
    firstNode: 256,
    nodeCount: 128,
    file: 'cortex.2of3.bin',
    sizes: [8, 8, 6],
    edgesPerNode: 3,
  },
  {
    ...STORED,
    name: 'old.bin',
    machine: 'fra',
    network: '0000000000000d01',
    shard: 0,
    shardCount: 1,
    firstNode: 0,
    nodeCount: 140,
    file: 'old.bin',
    tick: 9000,
    sizes: [14, 10],
    edgesPerNode: 2,
  },
];

const PEERS = [
  { name: '0b', where: 'Virginia', share: 0.34 },
  { name: '0c', where: 'Singapore', share: 0.24 },
  { name: '1b', where: 'Virginia', share: 0.24 },
  { name: '1c', where: 'Singapore', share: 0.18 },
];

const startedAt = Date.now();

function hash(a: number, b: number): number {
  let h = Math.imul(a + 1, 2654435761) ^ Math.imul(b + 7, 2246822519);
  h ^= h >>> 15;
  h = Math.imul(h, 3266489917);
  return (h ^ (h >>> 13)) >>> 0;
}

function nodeCount(replica: MockReplica): number {
  return replica.sizes.reduce((total, size) => total * size, 1);
}

// `record` counts within the replica's own section; the data is generated from the record's
// place in the whole network, so the parts of a network fit together.
function recordBytes(replica: MockReplica, section: string, record: number): number[] {
  const perNeuron = section === 'synapses' ? replica.edgesPerNode : 1;
  const index = replica.firstNode * perNeuron + record;
  const tick = replica.tick + Math.floor((Date.now() - startedAt) / 1000);
  // In a run some records change every tick, so the page has changes to show: info bytes 0–3
  // of every fifth neuron, info byte 0 of every seventh synapse and the "to" of one synapse in 61.
  const changes = (every: number, salt: number) =>
    replica.running && hash(index, salt) % every === 0;
  if (section === 'neurons') {
    const bytes = [1];
    const changing = changes(5, 7);
    for (let i = 0; i < NODE_BYTES - 1; i++) {
      bytes.push(changing && i < 4 ? hash(index + tick, i) & 255 : hash(index, i) & 255);
    }
    return bytes;
  }
  if (section === 'synapses') {
    let to = changes(61, 9)
      ? hash(index + tick, 99) % nodeCount(replica)
      : hash(index, 99) % nodeCount(replica);
    const bytes = [1];
    for (const size of replica.sizes) {
      const coordinate = to % size;
      to = Math.floor(to / size);
      bytes.push(coordinate & 255, coordinate >> 8);
    }
    const changing = changes(7, 8);
    for (let i = 0; i < EDGE_INFO_BYTES; i++) {
      bytes.push(
        changing && i === 0 ? hash(index + tick, 3) & 255 : hash(index, bytes.length) & 255,
      );
    }
    return bytes;
  }
  if (section === 'inboxes') {
    const bytes: number[] = [];
    for (let c = 0; c < replica.channels; c++) bytes.push(hash(index + tick, c) % 40, 0, 0, 0);
    return bytes;
  }
  const fires = hash(index, tick) % 9 === 0;
  return [fires ? 1 + (hash(index, 5) % 9) : 0, 0, 0, 0];
}

function traffic(replica: MockReplica) {
  const base = replica.running ? 3_000_000 + 1_000_000 * replica.shard : 0;
  const second = Math.floor(Date.now() / 1000);
  const samples = [];
  for (let i = 29; i >= 0; i--) {
    const at = second - i;
    samples.push({
      second: at,
      inBytes: Math.round(base * (0.75 + (hash(at, replica.shard) % 500) / 1000)),
      outBytes: Math.round(base * 0.9 * (0.75 + (hash(at, replica.shard + 50) % 500) / 1000)),
    });
  }
  const last = samples[samples.length - 1];
  const peers = PEERS.filter(peer => peer.name !== replica.name).map(peer => ({
    name: peer.name,
    where: peer.where,
    inBytes: Math.round(last.inBytes * peer.share),
    outBytes: Math.round(last.outBytes * peer.share),
    lastHeardMs: 40 + (hash(second, peer.name.charCodeAt(1)) % 300),
  }));
  return { samples, peers: replica.running ? peers : [] };
}

/** As `Traffic::history` in `rust/src/domain/traffic.rs`: the whole minutes of the last three hours. */
function trafficHistory(replica: MockReplica) {
  if (!replica.running) return { minutes: [] };
  const base = 60 * (3_000_000 + 1_000_000 * replica.shard);
  const last = Math.floor(Date.now() / 60_000) - 1;
  const minutes = [];
  for (let at = last - 179; at <= last; at++) {
    const wave = 0.6 + 0.4 * Math.sin(at / 20);
    minutes.push({
      minute: at,
      inBytes: Math.round(base * wave * (0.75 + (hash(at, replica.shard) % 500) / 1000)),
      outBytes: Math.round(
        base * 0.9 * wave * (0.75 + (hash(at, replica.shard + 50) % 500) / 1000),
      ),
    });
  }
  return { minutes };
}

const MOCK_EVENTS = [
  { kind: 'run', text: 'every shard has its quorum at tick 0: running until tick 1000000' },
  { kind: 'members', text: 'starting without replica(s) 1c: they join when they are up' },
  {
    kind: 'warning',
    text: "this replica's result of tick 4096 is not the committed one: taking the committed result from its group",
  },
  {
    kind: 'warning',
    text: 'took the result of tick 4096 from replica 0b: 64.00 KiB of its 18.40 MiB over the link',
  },
  { kind: 'run', text: 'wrote net.0of2.bin at tick 8192' },
];

/** As `Events::page` in `rust/src/domain/events.rs`. */
function events(replica: MockReplica, after: number) {
  if (!replica.running) return { events: [], next: 0 };
  const list = MOCK_EVENTS.map((event, number) => ({
    number,
    atMs: startedAt - 1000 * 60 * (MOCK_EVENTS.length - number),
    tick: [0, 0, 4096, 4096, 8192][number],
    ...event,
  }));
  return { events: list.filter(event => event.number >= after), next: list.length };
}

export const mockBaseQuery: BaseQueryFn<string | { url: string }> = async request => {
  const url = typeof request === 'string' ? request : request.url;
  const [path, query = ''] = url.split('?');
  const parts = path.split('/').filter(Boolean);
  const params = new URLSearchParams(query);
  if (parts.length === 1 && parts[0] === 'machines') return { data: MACHINES };
  if (parts.length === 1 && parts[0] === 'replicas') {
    const seconds = Math.floor((Date.now() - startedAt) / 1000);
    return {
      data: REPLICAS.map(replica => ({
        ...replica,
        tick: replica.running ? replica.tick + seconds : replica.tick,
      })),
    };
  }
  const name = decodeURIComponent(parts[1] ?? '');
  const machine = params.get('machine') ?? 'fra';
  const replica = REPLICAS.find(
    candidate => candidate.name === name && candidate.machine === machine,
  );
  if (parts[0] !== 'replicas' || !replica) {
    return { error: { status: 404, data: `unknown path ${path}` } };
  }
  if (parts[2] === 'traffic' && params.has('history')) return { data: trafficHistory(replica) };
  if (parts[2] === 'traffic') return { data: traffic(replica) };
  if (parts[2] === 'events') {
    return { data: events(replica, Number(params.get('after') ?? 0)) };
  }
  if (parts[2] === 'bytes') {
    const section = params.get('section') ?? 'neurons';
    const first = Number(params.get('first') ?? 0);
    const perNeuron = section === 'synapses' ? replica.edgesPerNode : 1;
    // As the monitor does: records past the end of the part are left out.
    const count = Math.min(
      Number(params.get('count') ?? 0),
      Math.max(0, replica.nodeCount * perNeuron - first),
    );
    const bytes: number[] = [];
    for (let i = 0; i < count; i++) bytes.push(...recordBytes(replica, section, first + i));
    return { data: bytes };
  }
  return { error: { status: 404, data: `unknown path ${path}` } };
};
