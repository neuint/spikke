import type { Network } from '@domain/network';
import { NODE_BYTES, Section } from '@domain/record';
import type { Replica } from '@domain/replica';
import { ReplicaState } from '@domain/replica';
import { changePieces, sectionsToRead } from '../useChangeReads';

const part = (shard: number, firstNode: number, nodeCount: number, running: boolean): Replica => ({
  name: `p${shard}`,
  machine: 'fra',
  network: 'n',
  shard,
  shardCount: 2,
  firstNode,
  nodeCount,
  file: `p${shard}.bin`,
  tier: 'gpu',
  adapter: '',
  tick: 0,
  state: running ? ReplicaState.Computing : ReplicaState.NotRunning,
  running,
  sizes: [firstNode + nodeCount],
  edgesPerNode: 3,
  channels: 1,
  error: null,
});

const networkOf = (parts: Replica[]): Network => {
  const nodeCount = parts.reduce((sum, each) => sum + each.nodeCount, 0);
  return {
    id: 'n',
    sizes: [nodeCount],
    edgesPerNode: 3,
    shardCount: parts.length,
    nodeCount,
    parts,
    missing: [],
  };
};

describe('changePieces', () => {
  it('reads every record of a network under the cap, in requests of at most 1 MiB', () => {
    const pieces = changePieces(
      networkOf([part(0, 0, 100_000, true)]),
      Section.Neurons,
      NODE_BYTES,
      null,
    );
    expect(pieces.every(piece => piece.count <= Math.floor(2 ** 20 / NODE_BYTES))).toBe(true);
    expect(pieces[0].first).toBe(0);
    expect(pieces.reduce((sum, piece) => sum + piece.count, 0)).toBe(100_000);
  });

  it('splits the synapses of a neuron into no two requests', () => {
    const pieces = changePieces(networkOf([part(0, 0, 100_000, true)]), Section.Synapses, 12, null);
    expect(pieces.every(piece => piece.first % 3 === 0 && piece.count % 3 === 0)).toBe(true);
    expect(pieces.reduce((sum, piece) => sum + piece.count, 0)).toBe(300_000);
  });

  it('reads only the parts that run', () => {
    const network = networkOf([part(0, 0, 100, true), part(1, 100, 100, false)]);
    const pieces = changePieces(network, Section.Neurons, NODE_BYTES, null);
    expect(pieces.map(piece => piece.part?.name)).toEqual(['p0']);
  });

  it('reads the neurons in view above the cap', () => {
    const network = networkOf([part(0, 0, 300_000, true)]);
    const runs = [
      { first: 10, end: 20 },
      { first: 25, end: 30 },
      { first: 500, end: 510 },
    ];
    expect(changePieces(network, Section.Neurons, NODE_BYTES, runs)).toEqual([
      { part: network.parts[0], first: 10, count: 20 },
      { part: network.parts[0], first: 500, count: 10 },
    ]);
    const many = Array.from({ length: 100 }, (_, at) => ({ first: at * 100, end: at * 100 + 5 }));
    expect(changePieces(network, Section.Neurons, NODE_BYTES, many)).toHaveLength(64);
    expect(changePieces(network, Section.Neurons, NODE_BYTES, null)).toEqual([]);
  });
});

describe('sectionsToRead', () => {
  const network = networkOf([part(0, 0, 100, true)]);
  const all = { neuronBytes: [0, 1], synapseBytes: [0], to: true };

  it('reads nothing with every toggle off', () => {
    expect(sectionsToRead(network, true, { neuronBytes: [], synapseBytes: [], to: false })).toEqual(
      {
        nodes: false,
        edges: false,
      },
    );
    expect(sectionsToRead(network, true, { neuronBytes: [], synapseBytes: [], to: true })).toEqual({
      nodes: false,
      edges: true,
    });
    expect(sectionsToRead(network, false, all)).toEqual({ nodes: false, edges: false });
    const still = networkOf([part(0, 0, 100, false)]);
    expect(sectionsToRead(still, true, all)).toEqual({ nodes: false, edges: false });
    expect(sectionsToRead(network, true, all)).toEqual({ nodes: true, edges: true });
  });
});
