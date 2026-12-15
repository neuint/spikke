import { HEADER_BYTES, MAX_DIMENSIONS, type Space, shardRange } from './space';

export type HeaderField = { name: string; from: number; to: number; tone: number; about: string };

/** The fields of the 360-byte header, as rust/src/domain/format/ lays them out. */
export const HEADER_FIELDS: HeaderField[] = [
  {
    name: 'magic',
    from: 0,
    to: 8,
    tone: 1,
    about: 'The ASCII letters SPIKKEGR. A file that starts with anything else is refused.',
  },
  {
    name: 'version',
    from: 8,
    to: 12,
    tone: 2,
    about:
      'The format version, 9. Bumped on any change to the layout, so old files are refused, not misread.',
  },
  {
    name: 'status',
    from: 12,
    to: 16,
    tone: 5,
    about:
      '0 = complete, 1 = being written. Set to 1 and synced before the first data write; set to 0 after the last sync.',
  },
  {
    name: 'node count',
    from: 16,
    to: 24,
    tone: 3,
    about:
      "Neurons in this file: the shard's part of the space, of any size from 1 that leaves a neuron for every other shard.",
  },
  {
    name: 'edges per node',
    from: 24,
    to: 32,
    tone: 4,
    about: 'Synapses of every neuron. The same for all of them.',
  },
  {
    name: 'record sizes',
    from: 32,
    to: 40,
    tone: 1,
    about:
      'Two u32: the neuron record size, 17, and the synapse record size, 6 + 2 for each dimension of the space (8 in a line, 26 in 10 dimensions). A file whose sizes differ is refused.',
  },
  {
    name: 'dimension count',
    from: 40,
    to: 44,
    tone: 2,
    about:
      'A u32: how many dimensions the space uses, D. The synapse record size and the sizes at byte 104 must agree with it, or the file is refused.',
  },
  {
    name: 'set-up hash',
    from: 44,
    to: 52,
    tone: 5,
    about:
      'A u64: a hash of the set-up files the file was created with, in their order; 0 without any. The parts of a network must have the same.',
  },
  {
    name: 'synapseTarget length',
    from: 52,
    to: 60,
    tone: 5,
    about:
      'A u64: the length of the synapseTarget section, the last of the file: for every neuron the list of the synapses that lead to it. It is the free pointer and a head per neuron (8 + 8 · neurons bytes) and then whole entries, 12 + 2 · D bytes each. A new file has an entry for every synapse of the network that leads to one of its neurons: all of them in a whole network. Any other length is refused.',
  },
  {
    name: 'shard',
    from: 60,
    to: 68,
    tone: 3,
    about:
      'Two u32: which part of the network this file is, from 0, and how many parts there are. 0 of 1 is the whole network.',
  },
  {
    name: 'channels',
    from: 68,
    to: 72,
    tone: 3,
    about:
      "A u32, 1 to 16: the inbox values every neuron has, the model's CHANNELS. It sets the size of the inbox section.",
  },
  {
    name: 'network id',
    from: 72,
    to: 80,
    tone: 4,
    about:
      'A u64, random for a new network and the same in every shard of it. It is how the monitor knows which files belong together.',
  },
  {
    name: 'tick',
    from: 80,
    to: 88,
    tone: 5,
    about:
      'A u64: how many ticks the network has been through. 0 in a new file; a run of N ticks adds N.',
  },
  {
    name: 'first neuron',
    from: 88,
    to: 96,
    tone: 3,
    about:
      "A u64: the index in the space of this file's first neuron. Shards follow each other in order, and each says where it starts: 0 for the first, and the last ends where the space ends.",
  },
  {
    name: 'model',
    from: 96,
    to: 104,
    tone: 1,
    about: "A u64: a hash of the model's source. A file runs only with the model that created it.",
  },
  {
    name: 'dimension sizes',
    from: 104,
    to: 360,
    tone: 2,
    about:
      'Room for 64 u32: the size of dimension 0, of dimension 1 and so on for the D dimensions the space uses, then 1 for the rest. 64 is not a limit of its own: a network has fewer than 2^64 neurons, so no space has more than 63 dimensions of 2 or more points.',
  },
];

export type Header = {
  space: Space;
  edges: bigint;
  k: number;
  n: number;
  first: bigint;
  end: bigint;
  nodes: bigint;
  channels: number;
  /**
   * The synapseTarget length of a new file: the free pointer, a head per neuron and an entry
   * per synapse that leads into it, counted as many as leave it: exact for a whole network; which
   * synapses lead into a part the model decides.
   */
  targets: bigint;
  bytes: number[];
};

function put(bytes: number[], at: number, value: bigint | number, size: number) {
  let rest = BigInt(value);
  for (let i = 0; i < size; i++) {
    bytes[at + i] = Number(rest & 255n);
    rest >>= 8n;
  }
}

/** The header of shard `k` of `n` of `space`, with the refusals spikke gives. */
export function encodeHeader(
  space: Space,
  edges: bigint,
  k: number,
  n: number,
  network: string,
  status: number,
  tick = 0n,
  channels = 1,
  model = '0',
): Header {
  if (edges === 0n) throw new Error('node count and edges per node must be at least 1');
  if (n < 1 || k < 0 || k >= n) {
    throw new Error(
      `shard ${k} of ${n}: shards are numbered from 0, so the last of ${n} is ${Math.max(0, n - 1)}`,
    );
  }
  const [first, end] = shardRange(space.total, k, n);
  const nodes = end - first;
  if (nodes === 0n) {
    throw new Error(
      `shard ${k}/${n} of a space of ${space.total} nodes would be empty: use at most one shard per node`,
    );
  }
  if (!/^[0-9a-f]{1,16}$/i.test(network)) throw new Error('--network is up to 16 hex digits');
  if (channels < 1 || channels > 16) {
    throw new Error(`${channels} channels: a model has 1 to 16 inbox values per node`);
  }
  if (!/^[0-9a-f]{1,16}$/i.test(model)) throw new Error('a model hash is up to 16 hex digits');
  const bytes: number[] = new Array(Number(HEADER_BYTES)).fill(0);
  [...'SPIKKEGR'].forEach((letter, i) => {
    bytes[i] = letter.charCodeAt(0);
  });
  put(bytes, 8, 9, 4);
  put(bytes, 12, status, 4);
  put(bytes, 16, nodes, 8);
  put(bytes, 24, edges, 8);
  put(bytes, 32, 17, 4);
  put(bytes, 36, space.edge, 4);
  put(bytes, 40, space.used, 4);
  for (let dimension = 0; dimension < MAX_DIMENSIONS; dimension++) {
    put(bytes, 104 + 4 * dimension, space.sizes[dimension] ?? 1, 4);
  }
  const targets = 8n + 8n * nodes + nodes * edges * (space.edge + 6n);
  put(bytes, 52, targets, 8);
  put(bytes, 60, k, 4);
  put(bytes, 64, n, 4);
  put(bytes, 72, BigInt(`0x${network}`), 8);
  put(bytes, 80, tick, 8);
  put(bytes, 68, channels, 4);
  put(bytes, 88, first, 8);
  put(bytes, 96, BigInt(`0x${model}`), 8);
  return { space, edges, k, n, first, end, nodes, channels, targets, bytes };
}
