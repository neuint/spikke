import { type ChangeMoments, FADE_MS } from '@domain/change';
import { indexOf, positionOf, type Sizes, type Slice } from '@domain/space';
import { type Drawing, DrawingKind } from './drawing';
import type { NeuronRange, ScenePoint } from './scene';

/** How brightly a point glows: its neurons' share, or its own glow, of each kind. */
export type Glow = { neuron: number; synapse: number };

/** 1 at the moment of a change, fading to 0 over `FADE_MS`; 0 when nothing changed. */
export function brightness(at: number | undefined, now: number): number {
  if (at === undefined) return 0;
  return Math.max(0, Math.min(1, 1 - (now - at) / FADE_MS));
}

/**
 * The glow of each point of a drawing. A neuron drawn on its own glows by itself; a dot of a
 * cloud by the mean of the neurons of its grid cell (the block of `drawing.steps` from its
 * coordinates, only the slice's coordinate of a sliced dimension), found from the moments, so
 * it costs as many steps as there are changes, never as many as the cell has neurons.
 */
export function pointGlows(
  drawing: Drawing,
  sizes: Sizes,
  slice: Slice,
  moments: ChangeMoments,
  now: number,
): Glow[] {
  if (drawing.kind === DrawingKind.Neurons) {
    return drawing.points.map(point => ({
      neuron: brightness(moments.neuron.get(point.index), now),
      synapse: brightness(moments.synapse.get(point.index), now),
    }));
  }
  const neuron = cellSums(sizes, slice, drawing.steps, moments.neuron, now);
  const synapse = cellSums(sizes, slice, drawing.steps, moments.synapse, now);
  return drawing.points.map(point => {
    const count = cellCount(sizes, slice, drawing.steps, point.index);
    return {
      neuron: (neuron.get(point.index) ?? 0) / count,
      synapse: (synapse.get(point.index) ?? 0) / count,
    };
  });
}

/** The brightness of the changed neurons summed by cell, keyed by the cell's first neuron. */
function cellSums(
  sizes: Sizes,
  slice: Slice,
  steps: number[],
  moments: ReadonlyMap<number, number>,
  now: number,
): Map<number, number> {
  const sums = new Map<number, number>();
  for (const [index, at] of moments) {
    const glow = brightness(at, now);
    if (glow === 0 || index >= sizes.reduce((count, size) => count * size, 1)) continue;
    const position = positionOf(sizes, index);
    if (position.some((coordinate, dimension) => (slice[dimension] ?? coordinate) !== coordinate))
      continue;
    const cell = indexOf(
      sizes,
      position.map(
        (coordinate, dimension) => slice[dimension] ?? coordinate - (coordinate % steps[dimension]),
      ),
    );
    sums.set(cell, (sums.get(cell) ?? 0) + glow);
  }
  return sums;
}

/** How many neurons the cell that starts at neuron `first` holds: fewer at the space's edge. */
function cellCount(sizes: Sizes, slice: Slice, steps: number[], first: number): number {
  const position = positionOf(sizes, first);
  return sizes.reduce(
    (count, size, dimension) =>
      count *
      (slice[dimension] === null ? Math.min(steps[dimension], size - position[dimension]) : 1),
    1,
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
