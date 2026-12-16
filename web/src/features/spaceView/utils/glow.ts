import { type ChangeMoments, FADE_MS } from '@domain/change';
import { nodeCount, positionOf, type Sizes, type Slice } from '@domain/space';
import type { NeuronRange, ScenePoint } from './scene';

/** How brightly a neuron glows for its own change and for a change of its synapses, 0 to 1. */
export type NeuronGlow = { index: number; neuron: number; synapse: number };

/** 1 at the moment of a change, fading to 0 over `FADE_MS`; 0 when nothing changed. */
export function brightness(at: number | undefined, now: number): number {
  if (at === undefined) return 0;
  return Math.max(0, Math.min(1, 1 - (now - at) / FADE_MS));
}

/**
 * The neurons that glow at `now`, each on its own (a small dot where it is, in a cloud too),
 * those on the slice only: the `limit` that changed last, newest first.
 */
export function glowingNeurons(
  moments: ChangeMoments,
  sizes: Sizes,
  slice: Slice,
  now: number,
  limit: number,
): NeuronGlow[] {
  const sliced = slice.some(coordinate => coordinate !== null);
  const latest = new Map<number, number>();
  for (const map of [moments.neuron, moments.synapse]) {
    for (const [index, at] of map) {
      if (brightness(at, now) > 0) latest.set(index, Math.max(at, latest.get(index) ?? at));
    }
  }
  const glows: NeuronGlow[] = [];
  const newest = [...latest].sort((a, b) => b[1] - a[1]);
  for (const [index] of newest) {
    if (glows.length >= limit) break;
    if (sliced && !onSlice(sizes, slice, index)) continue;
    glows.push({
      index,
      neuron: brightness(moments.neuron.get(index), now),
      synapse: brightness(moments.synapse.get(index), now),
    });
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

/** Whether anything still glows at `now`: a change younger than `FADE_MS`. */
export function isGlowing(moments: ChangeMoments, now: number): boolean {
  const fresh = (at: number) => now - at < FADE_MS;
  for (const at of moments.neuron.values()) if (fresh(at)) return true;
  for (const at of moments.synapse.values()) if (fresh(at)) return true;
  return moments.moves.some(move => fresh(move.at));
}
