import { type Replica, ReplicaState } from '@domain/replica';
import {
  gapsOf,
  networkOf,
  networksOf,
  partHolding,
  piecesOf,
  shortNetworkId,
  splitPieces,
} from '../network';

function part(shard: number, shardCount: number, over: Partial<Replica> = {}): Replica {
  // A 10 × 10 space: 100 neurons, split evenly.
  const firstNode = Math.floor((100 * shard) / shardCount);
  const end = Math.floor((100 * (shard + 1)) / shardCount);
  return {
    name: `part${shard}.bin`,
    machine: `m${shard}`,
    network: '00000000000000ab',
    shard,
    shardCount,
    firstNode,
    nodeCount: end - firstNode,
    file: `part${shard}.bin`,
    tier: '',
    adapter: '',
    tick: 0,
    state: ReplicaState.NotRunning,
    running: false,
    sizes: [10, 10],
    edgesPerNode: 3,
    channels: 0,
    error: null,
    ...over,
  };
}

describe('networksOf', () => {
  it('puts the parts of one network together, in the order of their neurons', () => {
    const [network, ...others] = networksOf([part(2, 4), part(0, 4), part(1, 4)]);
    expect(others).toHaveLength(0);
    expect(network.nodeCount).toBe(100);
    expect(network.parts.map(held => held.shard)).toEqual([0, 1, 2]);
    expect(network.missing).toEqual([3]);
  });

  it('keeps networks apart by id and by shape, and skips unreadable files', () => {
    const other = part(0, 1, { network: '00000000000000cd', name: 'other.bin' });
    const reshaped = part(0, 2, { sizes: [50, 2] });
    const broken = part(1, 2, { error: 'interrupted', network: '', shardCount: 0 });
    const networks = networksOf([part(0, 2), other, reshaped, broken]);
    expect(networks.map(network => network.parts.length)).toEqual([1, 1, 1]);
    expect(networkOf(networks, other)?.missing).toEqual([]);
    expect(networkOf(networks, part(1, 2))?.missing).toEqual([1]);
    expect(networkOf(networks, broken)).toBeUndefined();
  });

  it('prefers a running replica of a shard', () => {
    const running = part(0, 1, { name: 'live', running: true });
    const [network] = networksOf([part(0, 1), running, part(0, 1, { name: 'third' })]);
    expect(network.parts.map(held => held.name)).toEqual(['live']);
  });
});

describe('partHolding and piecesOf', () => {
  const [network] = networksOf([part(0, 4), part(1, 4), part(3, 4)]);

  it('finds the part that holds a neuron', () => {
    expect(partHolding(network, 24)?.shard).toBe(0);
    expect(partHolding(network, 25)?.shard).toBe(1);
    expect(partHolding(network, 60)).toBeUndefined();
    expect(partHolding(network, 99)?.shard).toBe(3);
  });

  it('splits a range into what each part holds, with gaps', () => {
    const pieces = piecesOf(network, 1, 20, 70).map(piece => [
      piece.part?.shard ?? null,
      piece.first,
      piece.count,
    ]);
    expect(pieces).toEqual([
      [0, 20, 5],
      [1, 0, 25],
      [null, 0, 25],
      [3, 0, 15],
    ]);
  });

  it('counts synapse records per neuron and stops at the end of the network', () => {
    const pieces = piecesOf(network, 3, 74, 1000).map(piece => [
      piece.part?.shard ?? null,
      piece.first,
      piece.count,
    ]);
    expect(pieces).toEqual([
      [0, 74, 1],
      [1, 0, 75],
      [null, 0, 75],
      [3, 0, 75],
    ]);
    expect(piecesOf(network, 1, 100, 5)).toEqual([]);
  });

  it('lists the neurons nobody holds', () => {
    expect(gapsOf(network)).toEqual([{ first: 50, end: 75 }]);
    const [ends] = networksOf([part(1, 4), part(2, 4)]);
    expect(gapsOf(ends)).toEqual([
      { first: 0, end: 25 },
      { first: 75, end: 100 },
    ]);
    const [whole] = networksOf([part(0, 1)]);
    expect(gapsOf(whole)).toEqual([]);
  });
});

describe('a network in shards of different sizes', () => {
  // A 7 × 11 × 13 space, 1001 neurons, as a network file splits it: 600, 300 and what is left.
  const sized = (shard: number, firstNode: number, nodeCount: number): Replica =>
    part(shard, 3, { sizes: [7, 11, 13], firstNode, nodeCount });
  const [network, ...others] = networksOf([
    sized(1, 600, 300),
    sized(2, 900, 101),
    sized(0, 0, 600),
  ]);

  it('is one network with no gaps', () => {
    expect(others).toHaveLength(0);
    expect(network.nodeCount).toBe(1001);
    expect(network.parts.map(held => held.shard)).toEqual([0, 1, 2]);
    expect(network.missing).toEqual([]);
    expect(gapsOf(network)).toEqual([]);
  });

  it('finds a neuron by where each part starts, not by an equal split', () => {
    expect(partHolding(network, 650)?.shard).toBe(1);
    expect(partHolding(network, 599)?.shard).toBe(0);
    expect(partHolding(network, 900)?.shard).toBe(2);
    expect(partHolding(network, 1000)?.shard).toBe(2);
  });

  it('splits a range at the end of the first part', () => {
    const pieces = piecesOf(network, 1, 590, 20).map(piece => [
      piece.part?.shard ?? null,
      piece.first,
      piece.count,
    ]);
    expect(pieces).toEqual([
      [0, 590, 10],
      [1, 0, 10],
    ]);
  });
});

describe('shortNetworkId', () => {
  it('drops the leading zeros', () => {
    expect(shortNetworkId('00000000000000ab')).toBe('ab');
    expect(shortNetworkId('0000000000000000')).toBe('0');
  });
});

describe('splitPieces', () => {
  it('splits pieces into requests of at most so many records', () => {
    const holder = part(0, 1);
    const split = splitPieces(
      [
        { part: holder, first: 3, count: 10 },
        { part: null, first: 0, count: 9 },
      ],
      4,
    );
    expect(split.map(piece => [piece.part?.name ?? null, piece.first, piece.count])).toEqual([
      ['part0.bin', 3, 4],
      ['part0.bin', 7, 4],
      ['part0.bin', 11, 2],
      [null, 0, 9],
    ]);
  });
});
