import { COORDINATE_BYTES, EDGE_INFO_BYTES, edgeBytes, NODE_BYTES, readU16 } from '@domain/record';
import { indexOf, isInside, type Position, type Sizes } from '@domain/space';
import type { Edge } from '../types';

/** The record byte of node info byte 0: byte 0 of a record is its version, which no tick writes. */
const NODE_INFO_AT = 1;

/** The record byte of the first coordinate of an edge's `to`, after its version. */
const EDGE_TO_AT = 1;

/** Whole records both reads hold. */
function sharedRecords(before: number[], after: number[], size: number): number {
  return Math.floor(Math.min(before.length, after.length) / size);
}

function differs(before: number[], after: number[], at: number, bytes: readonly number[]) {
  return bytes.some(byte => before[at + byte] !== after[at + byte]);
}

/**
 * The nodes whose record differs between two reads in one of `infoBytes` (info bytes,
 * 0 to 15). Both reads are node records from node `first` of the network on.
 */
export function changedNodes(
  before: number[],
  after: number[],
  first: number,
  infoBytes: readonly number[],
): number[] {
  const changed: number[] = [];
  if (infoBytes.length === 0) return changed;
  const records = sharedRecords(before, after, NODE_BYTES);
  for (let record = 0; record < records; record++) {
    if (differs(before, after, record * NODE_BYTES + NODE_INFO_AT, infoBytes)) {
      changed.push(first + record);
    }
  }
  return changed;
}

/** Where the edge record at `at` leads, or null when that is outside the space. */
function targetOf(record: number[], at: number, sizes: Sizes): number | null {
  const to: Position = sizes.map((_, dimension) =>
    readU16(record, at + EDGE_TO_AT + COORDINATE_BYTES * dimension),
  );
  return isInside(sizes, to) ? indexOf(sizes, to) : null;
}

/**
 * What changed of the edges between two reads, each from its source to the target it leads
 * to now (left out when that is outside the space): those that differ in one of `infoBytes`
 * (info bytes, 0 to 4), and, with `watchTo`, those whose `to` differs. Both reads are edge
 * records from the first edge of node `first` of the network on.
 */
export function changedEdges(
  before: number[],
  after: number[],
  first: number,
  sizes: Sizes,
  edgesPerNode: number,
  infoBytes: readonly number[],
  watchTo: boolean,
): { edges: Edge[]; moves: Edge[] } {
  const size = edgeBytes(sizes.length);
  const infoAt = size - EDGE_INFO_BYTES;
  const toBytes = Array.from({ length: COORDINATE_BYTES * sizes.length }, (_, byte) => byte);
  const edges: Edge[] = [];
  const moves: Edge[] = [];
  const records = sharedRecords(before, after, size);
  for (let record = 0; record < records; record++) {
    const at = record * size;
    const infoChanged = differs(before, after, at + infoAt, infoBytes);
    const moved = watchTo && differs(before, after, at + EDGE_TO_AT, toBytes);
    if (!infoChanged && !moved) continue;
    const target = targetOf(after, at, sizes);
    if (target === null) continue;
    const edge = { source: first + Math.floor(record / edgesPerNode), target };
    if (infoChanged) edges.push(edge);
    if (moved) moves.push(edge);
  }
  return { edges, moves };
}
