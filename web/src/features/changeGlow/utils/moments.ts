import { type ChangeMoments, type Changes, FADE_MS, MAX_MOVES_DRAWN } from '@domain/change';

/**
 * One piece of a section as one read answered it: `key` names the piece (the network, the
 * section, the part and its first record), `first` is the network's index of its first neuron,
 * and `bytes` its records, or null when the part didn't answer.
 */
export type Read = { key: string; first: number; bytes: number[] | null };

/** Nothing changed yet. */
export const NO_MOMENTS: ChangeMoments = { neuron: new Map(), synapse: new Map(), moves: [] };

/**
 * The moments after a read: every piece read is compared with the last good read of the same
 * piece (none yet: nothing to compare), what changed gets the moment `now`, and what changed
 * more than `FADE_MS` ago is forgotten, as are moves past the newest `MAX_MOVES_DRAWN`. A piece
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
  const neuron = new Map(moments.neuron);
  const synapse = new Map(moments.synapse);
  const moves = [...moments.moves];
  for (const read of reads) {
    if (read.bytes === null) continue;
    const last = before.get(read.key);
    before.set(read.key, read);
    if (!last) continue;
    const changes = compare(last, read);
    for (const index of changes.neurons) neuron.set(index, now);
    for (const index of changes.sources) synapse.set(index, now);
    for (const move of changes.moves) moves.push({ ...move, at: now });
  }
  const fresh = (at: number) => now - at <= FADE_MS;
  for (const [index, at] of neuron) if (!fresh(at)) neuron.delete(index);
  for (const [index, at] of synapse) if (!fresh(at)) synapse.delete(index);
  return {
    neuron,
    synapse,
    moves: moves.filter(move => fresh(move.at)).slice(-MAX_MOVES_DRAWN),
  };
}
