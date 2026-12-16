import type { Replica } from '@domain/replica';
import { nodeCount } from '@domain/space';
import type { Network, Piece } from '../types';

/** Parts belong together when they name the same network and agree on what it looks like. */
function networkKey(replica: Replica): string {
  return [replica.network, replica.sizes.join('x'), replica.edgesPerNode, replica.shardCount].join(
    '/',
  );
}

/**
 * The networks that `replicas` are parts of, in the order they first appear. Of several
 * replicas of one shard the first that is running is taken, else the first. Unreadable files
 * belong to no network.
 */
export function networksOf(replicas: Replica[]): Network[] {
  const networks = new Map<string, Network>();
  for (const replica of replicas) {
    if (replica.error !== null || replica.shardCount === 0) continue;
    const key = networkKey(replica);
    let network = networks.get(key);
    if (!network) {
      network = {
        id: replica.network,
        sizes: replica.sizes,
        edgesPerNode: replica.edgesPerNode,
        shardCount: replica.shardCount,
        nodeCount: nodeCount(replica.sizes),
        parts: [],
        missing: [],
      };
      networks.set(key, network);
    }
    const at = network.parts.findIndex(part => part.shard === replica.shard);
    if (at < 0) network.parts.push(replica);
    else if (replica.running && !network.parts[at].running) network.parts[at] = replica;
  }
  for (const network of networks.values()) {
    network.parts.sort((a, b) => a.firstNode - b.firstNode);
    for (let shard = 0; shard < network.shardCount; shard++) {
      if (!network.parts.some(part => part.shard === shard)) network.missing.push(shard);
    }
  }
  return [...networks.values()];
}

/** The network `replica` is a part of. */
export function networkOf(networks: Network[], replica: Replica): Network | undefined {
  return networks.find(
    network =>
      network.id === replica.network &&
      network.shardCount === replica.shardCount &&
      network.edgesPerNode === replica.edgesPerNode &&
      network.sizes.join('x') === replica.sizes.join('x'),
  );
}

/** The part that holds neuron `neuron`, if a reachable machine has it. */
export function partHolding(network: Network, neuron: number): Replica | undefined {
  return network.parts.find(
    part => neuron >= part.firstNode && neuron < part.firstNode + part.nodeCount,
  );
}

/**
 * Splits records `first .. first + count` of a network-wide section into the runs each part
 * holds, with gaps where nobody holds them. A section has `perNeuron` records per neuron (1, or
 * the edges per neuron for synapses). Records past the end of the network are left out.
 */
export function piecesOf(
  network: Network,
  perNeuron: number,
  first: number,
  count: number,
): Piece[] {
  const end = Math.min(first + count, network.nodeCount * perNeuron);
  const pieces: Piece[] = [];
  let at = first;
  for (const part of network.parts) {
    if (at >= end) break;
    const partFirst = part.firstNode * perNeuron;
    const partEnd = partFirst + part.nodeCount * perNeuron;
    if (partEnd <= at) continue;
    if (partFirst > at) {
      const gapEnd = Math.min(partFirst, end);
      pieces.push({ part: null, first: 0, count: gapEnd - at });
      at = gapEnd;
      if (at >= end) break;
    }
    const pieceEnd = Math.min(partEnd, end);
    pieces.push({ part, first: at - partFirst, count: pieceEnd - at });
    at = pieceEnd;
  }
  if (at < end) pieces.push({ part: null, first: 0, count: end - at });
  return pieces;
}

/** The runs of neurons no reachable machine holds: `first` up to but not including `end`. */
export function gapsOf(network: Network): { first: number; end: number }[] {
  const gaps: { first: number; end: number }[] = [];
  let at = 0;
  for (const piece of piecesOf(network, 1, 0, network.nodeCount)) {
    if (!piece.part) gaps.push({ first: at, end: at + piece.count });
    at += piece.count;
  }
  return gaps;
}

/**
 * The pieces cut so none has more than `maxRecords` records: a request for bytes may ask for only
 * so many. A gap stays whole, since nothing is asked for it.
 */
export function splitPieces(pieces: Piece[], maxRecords: number): Piece[] {
  const split: Piece[] = [];
  for (const piece of pieces) {
    if (!piece.part) {
      split.push(piece);
      continue;
    }
    for (let at = 0; at < piece.count; at += maxRecords) {
      split.push({
        part: piece.part,
        first: piece.first + at,
        count: Math.min(maxRecords, piece.count - at),
      });
    }
  }
  return split;
}

/** A network's id in short: enough to tell networks apart at a glance. */
export function shortNetworkId(id: string): string {
  return id.replace(/^0+(?=.)/, '');
}
