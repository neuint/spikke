import { BLINK_MS, type ChangeMoments } from '@domain/change';
import { nodeCount, positionOf, type Sizes, type Slice } from '@domain/space';
import type { NeuronRange, ScenePoint } from './scene';

/** Whether a change at `at` still blinks at `now`: for `BLINK_MS`; false when nothing changed. */
export function isLit(at: number | undefined, now: number): boolean {
  return at !== undefined && now - at < BLINK_MS;
}

/**
 * The neurons whose own change blinks at `now`, each a small dot where it is (in a cloud too),
 * those on the slice only: the `limit` that changed last, newest first.
 */
export function glowingNeurons(
  moments: ChangeMoments,
  sizes: Sizes,
  slice: Slice,
  now: number,
  limit: number,
): number[] {
  const sliced = slice.some(coordinate => coordinate !== null);
  const newest = [...moments.neuron].filter(([, at]) => isLit(at, now)).sort((a, b) => b[1] - a[1]);
  const glows: number[] = [];
  for (const [index] of newest) {
    if (glows.length >= limit) break;
    if (sliced && !onSlice(sizes, slice, index)) continue;
    glows.push(index);
  }
  return glows;
}

function onSlice(sizes: Sizes, slice: Slice, index: number): boolean {
  if (index < 0 || index >= nodeCount(sizes)) return false;
  return positionOf(sizes, index).every(
    (coordinate, dimension) => (slice[dimension] ?? coordinate) === coordinate,
  );
}

/**
 * The runs of consecutive indices among the points, nearest to `centre` first (by the nearest
 * point of each run), so that reading only the first ones reads what is in the middle.
 */
export function runsInView(points: ScenePoint[], centre: { x: number; y: number }): NeuronRange[] {
  const sorted = [...points].sort((a, b) => a.index - b.index);
  const runs: (NeuronRange & { distance: number })[] = [];
  for (const point of sorted) {
    const distance = (point.x - centre.x) ** 2 + (point.y - centre.y) ** 2;
    const last = runs[runs.length - 1];
    if (last && last.end === point.index) {
      last.end += 1;
      last.distance = Math.min(last.distance, distance);
    } else runs.push({ first: point.index, end: point.index + 1, distance });
  }
  return runs.sort((a, b) => a.distance - b.distance).map(({ first, end }) => ({ first, end }));
}

/** When the last blink of the moments ends: `BLINK_MS` after the newest change. */
export function blinkEnd(moments: ChangeMoments): number {
  let newest = Number.NEGATIVE_INFINITY;
  for (const at of moments.neuron.values()) newest = Math.max(newest, at);
  for (const synapse of moments.synapses) newest = Math.max(newest, synapse.at);
  for (const move of moments.moves) newest = Math.max(newest, move.at);
  return newest + BLINK_MS;
}
