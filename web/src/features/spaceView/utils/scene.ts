import {
  isOnSlice,
  nodeCount,
  type Point3,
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
  /** Larger is further away. */
  depth: number;
  /** Size factor from perspective. */
  scale: number;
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

/** A camera that fits a space: how many pixels a unit is, and how far away the camera stands. */
type Lens = { zoom: number; distance: number };

function toScreen(point: Point3, camera: Camera, lens: Lens, width: number, height: number) {
  const { zoom, distance } = lens;
  const cosYaw = Math.cos(camera.yaw);
  const sinYaw = Math.sin(camera.yaw);
  const cosPitch = Math.cos(camera.pitch);
  const sinPitch = Math.sin(camera.pitch);
  const x = point[0] * cosYaw + point[2] * sinYaw;
  const z = -point[0] * sinYaw + point[2] * cosYaw;
  const y = point[1] * cosPitch - z * sinPitch;
  const depth = point[1] * sinPitch + z * cosPitch;
  // The nearest a point comes is a quarter of the distance: whatever is turned into view, no
  // point gets behind the camera, where its size would be negative.
  const scale = distance / Math.max(distance / 4, distance + depth);
  return {
    x: width / 2 + camera.panX + x * zoom * scale,
    y: height / 2 + camera.panY - y * zoom * scale,
    depth,
    scale,
  };
}

/**
 * The lens for a space at the camera's zoom. The camera stands twice the space's extent away
 * (never nearer than 14), so a large space is seen whole and not from inside.
 */
function lensOf(sizes: Sizes, camera: Camera, width: number, height: number): Lens {
  const extent = extentOf(sizes);
  return {
    zoom: ((Math.min(width, height) * 0.8) / extent) * camera.zoom,
    distance: Math.max(14, 2 * extent),
  };
}

/**
 * How far apart the drawn neurons are: every neuron while the space has at most `limit`, else
 * every `stride`-th, so the drawing always spans the whole space.
 */
export function strideFor(neurons: number, limit: number): number {
  return Math.max(1, Math.ceil(neurons / limit));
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
  const lens = lensOf(sizes, camera, width, height);
  const point = project(matrix, sizes, positionOf(sizes, index));
  return { index, ...toScreen(point, camera, lens, width, height) };
}

/**
 * Screen positions of the drawn neurons that are on the slice, furthest first: at most `limit`
 * of them, spread over the whole space (see `strideFor`).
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
  const lens = lensOf(sizes, camera, width, height);
  const count = nodeCount(sizes);
  const stride = strideFor(count, limit);
  const points: ScenePoint[] = [];
  for (let index = 0; index < count; index += stride) {
    const position = positionOf(sizes, index);
    if (!isOnSlice(position, slice)) continue;
    points.push({
      index,
      ...toScreen(project(matrix, sizes, position), camera, lens, width, height),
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
