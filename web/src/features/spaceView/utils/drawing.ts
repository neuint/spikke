import type { ProjectionMatrix, Sizes, Slice } from '@domain/space';
import { MAX_NEURONS_DRAWN, MAX_NEURONS_SHOWN, NEURON_SPACING } from '../constants';
import { neuronsInView } from './neuronsInView';
import { buildScene, type Camera, pixelsPerUnit, type ScenePoint, stepsFor } from './scene';

export enum DrawingKind {
  /** Every neuron in view, each a dot: a target is always on one. */
  Neurons = 'neurons',
  /** Too dense to tell neurons apart: some of them, spread over the space, as a haze. */
  Cloud = 'cloud',
}

/**
 * What the view draws: the points, furthest first, the radius of each dot in pixels, and how far
 * apart the drawn neurons are along each dimension (all 1 for neurons drawn one by one): a dot
 * of a cloud stands for the block of that many neurons from its own.
 */
export type Drawing = { kind: DrawingKind; points: ScenePoint[]; radius: number; steps: number[] };

/** The radius of a neuron drawn on its own. */
export const NEURON_RADIUS = 2.4;

/**
 * Neurons one by one once neighbours are `NEURON_SPACING` pixels apart and at most
 * `MAX_NEURONS_SHOWN` are in view; otherwise a cloud of at most `MAX_NEURONS_DRAWN`, each a
 * dot wide enough to reach its neighbours in the cloud, so none reads as one neuron.
 */
export function drawingFor(
  sizes: Sizes,
  matrix: ProjectionMatrix,
  slice: Slice,
  camera: Camera,
  width: number,
  height: number,
): Drawing {
  const spacing = pixelsPerUnit(sizes, camera, width, height);
  if (spacing >= NEURON_SPACING) {
    const shown = neuronsInView(sizes, matrix, slice, camera, width, height, MAX_NEURONS_SHOWN);
    if (shown) {
      shown.sort((a, b) => b.depth - a.depth);
      const steps = sizes.map(() => 1);
      return { kind: DrawingKind.Neurons, points: shown, radius: NEURON_RADIUS, steps };
    }
  }
  const points = buildScene(sizes, matrix, slice, camera, width, height, MAX_NEURONS_DRAWN);
  const steps = stepsFor(sizes, slice, MAX_NEURONS_DRAWN);
  const radius = Math.max(NEURON_RADIUS * 1.5, spacing * Math.max(...steps) * 0.7);
  return { kind: DrawingKind.Cloud, points, radius, steps };
}
