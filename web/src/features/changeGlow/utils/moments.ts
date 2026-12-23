import {
  BLINK_MS,
  type ChangeMoments,
  type Changes,
  type EdgeMoment,
  MAX_EDGES_DRAWN,
} from '@domain/change';

/**
 * One piece of a section as one read answered it: `key` names the piece (the network, the
 * section, the part and its first record), `first` is the network's index of its first node,
 * and `bytes` its records, or null when the part didn't answer.
 */
export type Read = { key: string; first: number; bytes: number[] | null };

/** Nothing changed yet. */
export const NO_MOMENTS: ChangeMoments = { node: new Map(), edges: [], moves: [] };

/**
 * The moments after a read: every piece read is compared with the last good read of the same
 * piece (none yet: nothing to compare), what changed gets the moment `now`, and what changed
 * more than `BLINK_MS` ago is forgotten, as are edges past the newest `MAX_EDGES_DRAWN` of
 * each kind. A piece
 * that wasn't read keeps its last good read, so it is never compared with nothing. `before`
 * holds the last good read of each piece and is updated in place.
 */
export function noteRead(
  moments: ChangeMoments,
  before: Map<string, Read>,
  reads: Read[],
  compare: (before: Read, after: Read) => Changes,
  now: number,
): ChangeMoments {
  const node = new Map(moments.node);
  const edges = [...moments.edges];
  const moves = [...moments.moves];
  for (const read of reads) {
    if (read.bytes === null) continue;
    const last = before.get(read.key);
    before.set(read.key, read);
    if (!last) continue;
    const changes = compare(last, read);
    for (const index of changes.nodes) node.set(index, now);
    for (const edge of changes.edges) edges.push({ ...edge, at: now });
    for (const move of changes.moves) moves.push({ ...move, at: now });
  }
  const fresh = (at: number) => now - at <= BLINK_MS;
  for (const [index, at] of node) if (!fresh(at)) node.delete(index);
  const newest = (all: EdgeMoment[]) => all.filter(edge => fresh(edge.at)).slice(-MAX_EDGES_DRAWN);
  return { node, edges: newest(edges), moves: newest(moves) };
}
