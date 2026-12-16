import {
  indexOf,
  nodeCount,
  type Point3,
  type Position,
  type ProjectionMatrix,
  positionOf,
  project,
  SHOWN_DIMENSIONS,
  type Sizes,
  type Slice,
} from '@domain/space';
import { ViewMode } from '../enums';

export type Camera = {
  yaw: number;
  pitch: number;
  /** 1 fits the whole space into the view; larger is closer. */
  zoom: number;
  /** How far the picture is moved from the centre of the view, in pixels. */
  panX: number;
  panY: number;
};

export const MIN_ZOOM = 0.25;
export const MAX_ZOOM = 16;
const ZOOM_STEP = 1.4;

/**
 * Zooms by `factor`, within the limits, keeping the point of the picture at (`atX`, `atY`) where
 * it is. The point is given in pixels from the centre of the view.
 */
export function zoomedAt(camera: Camera, factor: number, atX: number, atY: number): Camera {
  const zoom = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, camera.zoom * factor));
  const ratio = zoom / camera.zoom;
  return {
    ...camera,
    zoom,
    panX: atX - (atX - camera.panX) * ratio,
    panY: atY - (atY - camera.panY) * ratio,
  };
}

/** One step closer (`direction` 1) or further (-1), around the centre of the view. */
export function zoomed(camera: Camera, direction: 1 | -1): Camera {
  return zoomedAt(camera, direction === 1 ? ZOOM_STEP : 1 / ZOOM_STEP, 0, 0);
}

export function panned(camera: Camera, dx: number, dy: number): Camera {
  return { ...camera, panX: camera.panX + dx, panY: camera.panY + dy };
}

/** Whether dragging turns the space. A flat space has nothing to turn, so dragging moves it. */
export function canOrbit(sizes: Sizes): boolean {
  return sizes.length > 2;
}

export type ScenePoint = {
  index: number;
  x: number;
  y: number;
  /** Larger is further away: what is drawn first. */
  depth: number;
};

/**
 * The slice filter of a view: only dimensions past the third can be hidden. `hidden[h]` is the
 * coordinate shown of dimension `3 + h`, 0 when it was never set.
 */
export function sliceOf(sizes: Sizes, mode: ViewMode, hidden: number[]): Slice {
  const slice: Slice = sizes.map(() => null);
  if (mode !== ViewMode.Slice) return slice;
  for (let dimension = SHOWN_DIMENSIONS; dimension < sizes.length; dimension++) {
    const wanted = hidden[dimension - SHOWN_DIMENSIONS] ?? 0;
    slice[dimension] = Math.min(wanted, sizes[dimension] - 1);
  }
  return slice;
}

/** The camera that fits the whole space: a flat space from above, others slightly turned. */
export function initialCamera(sizes: Sizes): Camera {
  const centred = { zoom: 1, panX: 0, panY: 0 };
  return canOrbit(sizes) ? { yaw: 0.6, pitch: 0.35, ...centred } : { yaw: 0, pitch: 0, ...centred };
}

/** The largest of the drawn sizes, with room for the dimensions turned into view. */
function extentOf(sizes: Sizes): number {
  return Math.max(...sizes.slice(0, SHOWN_DIMENSIONS)) + (sizes.length > SHOWN_DIMENSIONS ? 2 : 0);
}

/**
 * Where a point of the space is on the screen, `zoom` pixels a unit. There is no perspective:
 * depth only orders the drawing, so neurons that differ only along the direction the camera
 * looks are drawn at one place, at one size.
 */
function toScreen(point: Point3, camera: Camera, zoom: number, width: number, height: number) {
  const cosYaw = Math.cos(camera.yaw);
  const sinYaw = Math.sin(camera.yaw);
  const cosPitch = Math.cos(camera.pitch);
  const sinPitch = Math.sin(camera.pitch);
  const x = point[0] * cosYaw + point[2] * sinYaw;
  const z = -point[0] * sinYaw + point[2] * cosYaw;
  const y = point[1] * cosPitch - z * sinPitch;
  const depth = point[1] * sinPitch + z * cosPitch;
  return {
    x: width / 2 + camera.panX + x * zoom,
    y: height / 2 + camera.panY - y * zoom,
    depth,
  };
}

/** Pixels a unit of the space is at the camera's zoom: at zoom 1 the space fits the view. */
export function pixelsPerUnit(sizes: Sizes, camera: Camera, width: number, height: number): number {
  return ((Math.min(width, height) * 0.8) / extentOf(sizes)) * camera.zoom;
}

/** Where each position of the space is on the screen, for a camera. */
export function screenOf(
  sizes: Sizes,
  matrix: ProjectionMatrix,
  camera: Camera,
  width: number,
  height: number,
): (position: Position) => Omit<ScenePoint, 'index'> {
  const zoom = pixelsPerUnit(sizes, camera, width, height);
  return position => toScreen(project(matrix, sizes, position), camera, zoom, width, height);
}

/** How many coordinates of each dimension a drawing with `steps` has: one where it is sliced. */
function drawnAlong(sizes: Sizes, slice: Slice, steps: number[]): number[] {
  return sizes.map((size, dimension) =>
    slice[dimension] === null ? Math.ceil(size / steps[dimension]) : 1,
  );
}

/**
 * How far apart the drawn neurons are along each dimension: 1 everywhere while the slice has
 * at most `limit` neurons; else the step of the dimension with the most coordinates drawn is
 * doubled until it has. The drawn neurons are a grid that spans every dimension: every
 * `k`-th neuron by index wouldn't, since a `k` that divides the first size draws only a few of
 * its coordinates (every 16th of a 64 × 64 × 16 space is on the planes x = 0, 16, 32, 48).
 */
export function stepsFor(sizes: Sizes, slice: Slice, limit: number): number[] {
  const steps = sizes.map(() => 1);
  for (;;) {
    const along = drawnAlong(sizes, slice, steps);
    if (along.reduce((count, coordinates) => count * coordinates, 1) <= limit) return steps;
    const widest = along.indexOf(Math.max(...along));
    steps[widest] *= 2;
  }
}

/** The screen position of one neuron, wherever the slice is. */
export function placeNeuron(
  sizes: Sizes,
  matrix: ProjectionMatrix,
  camera: Camera,
  width: number,
  height: number,
  index: number,
): ScenePoint | null {
  if (index < 0 || index >= nodeCount(sizes)) return null;
  const zoom = pixelsPerUnit(sizes, camera, width, height);
  const point = project(matrix, sizes, positionOf(sizes, index));
  return { index, ...toScreen(point, camera, zoom, width, height) };
}

/**
 * Screen positions of the drawn neurons, all on the slice, furthest first: at most `limit` of
 * them, a grid over the whole space (see `stepsFor`).
 */
export function buildScene(
  sizes: Sizes,
  matrix: ProjectionMatrix,
  slice: Slice,
  camera: Camera,
  width: number,
  height: number,
  limit: number,
): ScenePoint[] {
  const zoom = pixelsPerUnit(sizes, camera, width, height);
  const steps = stepsFor(sizes, slice, limit);
  const along = drawnAlong(sizes, slice, steps);
  const count = along.reduce((total, coordinates) => total * coordinates, 1);
  const points: ScenePoint[] = [];
  for (let drawn = 0; drawn < count; drawn++) {
    // The `drawn`-th point of the grid, dimension 0 the least significant.
    let rest = drawn;
    const position = along.map((coordinates, dimension) => {
      const at = rest % coordinates;
      rest = Math.floor(rest / coordinates);
      return slice[dimension] ?? at * steps[dimension];
    });
    points.push({
      index: indexOf(sizes, position),
      ...toScreen(project(matrix, sizes, position), camera, zoom, width, height),
    });
  }
  return points.sort((a, b) => b.depth - a.depth);
}

/** A run of neurons, `first` up to but not including `end`. */
export type NeuronRange = { first: number; end: number };

/** Whether `index` is in one of `ranges`. */
export function isInRanges(ranges: NeuronRange[], index: number): boolean {
  return ranges.some(range => index >= range.first && index < range.end);
}

/** The neuron nearest to a screen point, within `radius` pixels. */
export function pickNeuron(
  points: ScenePoint[],
  x: number,
  y: number,
  radius: number,
): number | null {
  let best: number | null = null;
  let bestDistance = radius * radius;
  for (const point of points) {
    const distance = (point.x - x) ** 2 + (point.y - y) ** 2;
    if (distance <= bestDistance) {
      bestDistance = distance;
      best = point.index;
    }
  }
  return best;
}
