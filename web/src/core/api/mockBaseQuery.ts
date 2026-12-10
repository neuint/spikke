import type { BaseQueryFn } from '@reduxjs/toolkit/query';

// Stands in for `spikke monitor` until it exists: the same requests, answered with generated data.
// Core must not import from other layers, so the few record sizes it needs are repeated here.
const NODE_BYTES = 17;
const EDGE_BYTES = 16;

type MockReplica = {
  name: string;
  shard: number;
  file: string;
  tier: string;
  adapter: string;
  tick: number;
  state: string;
  running: boolean;
  sizes: number[];
  edgesPerNode: number;
  channels: number;
};

const REPLICAS: MockReplica[] = [
  {
    name: '0a',
    shard: 0,
    file: 'net.0of2.bin',
    tier: 'gpu',
    adapter: 'example GPU',
    tick: 18233,
    state: 'computing',
    running: true,
    sizes: [5, 5, 4, 3, 3],
    edgesPerNode: 3,
    channels: 1,
  },
  {
    name: '1a',
    shard: 1,
    file: 'net.1of2.bin',
    tier: 'file',
    adapter: 'example GPU',
    tick: 18233,
    state: 'voted',
    running: true,
    sizes: [8, 8, 6],
    edgesPerNode: 3,
    channels: 2,
  },
  {
    name: 'old.bin',
    shard: 0,
    file: 'old.bin',
    tier: '',
    adapter: '',
    tick: 9000,
    state: 'not_running',
    running: false,
    sizes: [14, 10],
    edgesPerNode: 2,
    channels: 1,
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

function recordBytes(replica: MockReplica, section: string, index: number): number[] {
  const tick = replica.tick + Math.floor((Date.now() - startedAt) / 1000);
  if (section === 'neurons') {
    const bytes = [1];
    for (let i = 0; i < NODE_BYTES - 1; i++) bytes.push(hash(index, i) & 255);
    return bytes;
  }
  if (section === 'synapses') {
    let to = hash(index, 99) % nodeCount(replica);
    const bytes = [1];
    for (let d = 0; d < 5; d++) {
      const size = replica.sizes[d] ?? 1;
      const coordinate = to % size;
      to = Math.floor(to / size);
      bytes.push(coordinate & 255, coordinate >> 8);
    }
    while (bytes.length < EDGE_BYTES) bytes.push(hash(index, bytes.length) & 255);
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

export const mockBaseQuery: BaseQueryFn<string> = async url => {
  const [path, query = ''] = url.split('?');
  const parts = path.split('/').filter(Boolean);
  if (parts.length === 1 && parts[0] === 'replicas') {
    const seconds = Math.floor((Date.now() - startedAt) / 1000);
    return {
      data: REPLICAS.map(replica => ({
        ...replica,
        tick: replica.running ? replica.tick + seconds : replica.tick,
      })),
    };
  }
  const replica = REPLICAS.find(candidate => candidate.name === decodeURIComponent(parts[1] ?? ''));
  if (parts[0] !== 'replicas' || !replica) {
    return { error: { status: 404, data: `unknown path ${path}` } };
  }
  if (parts[2] === 'traffic') return { data: traffic(replica) };
  if (parts[2] === 'bytes') {
    const params = new URLSearchParams(query);
    const section = params.get('section') ?? 'neurons';
    const first = Number(params.get('first') ?? 0);
    const count = Number(params.get('count') ?? 0);
    const bytes: number[] = [];
    for (let i = 0; i < count; i++) bytes.push(...recordBytes(replica, section, first + i));
    return { data: bytes };
  }
  return { error: { status: 404, data: `unknown path ${path}` } };
};
