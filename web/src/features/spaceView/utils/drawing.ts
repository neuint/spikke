import type { ProjectionMatrix, Sizes, Slice } from '@domain/space';
import { MAX_NODES_DRAWN, MAX_NODES_SHOWN, NODE_SPACING } from '../constants';
import { nodesInView } from './nodesInView';
import { buildScene, type Camera, pixelsPerUnit, type ScenePoint, stepsFor } from './scene';

export enum DrawingKind {
  /** Every node in view, each a dot: a target is always on one. */
  Nodes = 'nodes',
  /** Too dense to tell nodes apart: some of them, spread over the space, as a haze. */
  Cloud = 'cloud',
}

/** What the view draws: the points, furthest first, and the radius of each dot in pixels. */
export type Drawing = { kind: DrawingKind; points: ScenePoint[]; radius: number };

/** The radius of a node drawn on its own. */
export const NODE_RADIUS = 2.4;

/**
 * Nodes one by one once neighbours are `NODE_SPACING` pixels apart and at most
 * `MAX_NODES_SHOWN` are in view; otherwise a cloud of at most `MAX_NODES_DRAWN`, each a
 * dot wide enough to reach its neighbours in the cloud, so none reads as one node.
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
  if (spacing >= NODE_SPACING) {
    const shown = nodesInView(sizes, matrix, slice, camera, width, height, MAX_NODES_SHOWN);
    if (shown) {
      shown.sort((a, b) => b.depth - a.depth);
      return { kind: DrawingKind.Nodes, points: shown, radius: NODE_RADIUS };
    }
  }
  const points = buildScene(sizes, matrix, slice, camera, width, height, MAX_NODES_DRAWN);
  const step = Math.max(...stepsFor(sizes, slice, MAX_NODES_DRAWN));
  const radius = Math.max(NODE_RADIUS * 1.5, spacing * step * 0.7);
  return { kind: DrawingKind.Cloud, points, radius };
}
