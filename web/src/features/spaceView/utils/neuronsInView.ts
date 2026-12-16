import type { Position, ProjectionMatrix, Sizes, Slice } from '@domain/space';
import { type Camera, type ScenePoint, screenOf } from './scene';

/** How far outside the view a neuron is still drawn, in pixels: a dot on the edge shows in part. */
export const VIEW_MARGIN = 8;

/** A move on the screen: where a point goes, and how much further away it gets. */
type Move = { x: number; y: number; depth: number };

/** How far some dimensions can move a point across the screen, at least and at most. */
type Reach = { minX: number; maxX: number; minY: number; maxY: number };

const NONE: Reach = { minX: 0, maxX: 0, minY: 0, maxY: 0 };

/**
 * Every neuron on the slice whose point is in the view (within `VIEW_MARGIN`), or null when
 * there are more than `limit`. Without perspective the screen is linear in the coordinates, so
 * the coordinates of each dimension that can still put a neuron on the screen are a range, given
 * those of the dimensions above it and how far the ones below can move it: the space is never
 * walked neuron by neuron, only what is in view, and finding them costs what drawing them does.
 */
export function neuronsInView(
  sizes: Sizes,
  matrix: ProjectionMatrix,
  slice: Slice,
  camera: Camera,
  width: number,
  height: number,
  limit: number,
): ScenePoint[] | null {
  const screen = screenOf(sizes, matrix, camera, width, height);
  const zero: Position = sizes.map(() => 0);
  const origin = screen(zero);
  const steps: Move[] = sizes.map((_, dimension) => {
    const unit = [...zero];
    unit[dimension] = 1;
    const moved = screen(unit);
    return { x: moved.x - origin.x, y: moved.y - origin.y, depth: moved.depth - origin.depth };
  });
  const ranges = sizes.map((size, dimension): [number, number] => {
    const sliced = slice[dimension];
    return sliced === null || sliced === undefined ? [0, size - 1] : [sliced, sliced];
  });
  // `below[d]`: how far dimensions 0 to d - 1 can move a point.
  const below: Reach[] = [NONE];
  for (const [dimension, [first, last]] of ranges.entries()) {
    const step = steps[dimension];
    const reach = below[dimension];
    below.push({
      minX: reach.minX + Math.min(step.x * first, step.x * last),
      maxX: reach.maxX + Math.max(step.x * first, step.x * last),
      minY: reach.minY + Math.min(step.y * first, step.y * last),
      maxY: reach.maxY + Math.max(step.y * first, step.y * last),
    });
  }
  const strides: number[] = [];
  let stride = 1;
  for (const size of sizes) {
    strides.push(stride);
    stride *= size;
  }

  const points: ScenePoint[] = [];
  const left = -VIEW_MARGIN;
  const right = width + VIEW_MARGIN;
  const top = -VIEW_MARGIN;
  const bottom = height + VIEW_MARGIN;
  // Adds the neurons in view whose coordinates above `dimension` are given, the point and index
  // they make so far; false once there are more than the limit.
  const visit = (dimension: number, at: Move, index: number): boolean => {
    const step = steps[dimension];
    const reach = below[dimension];
    const [first, last] = ranges[dimension];
    const [fromX, toX] = along(step.x, at.x + reach.minX, at.x + reach.maxX, left, right);
    const [fromY, toY] = along(step.y, at.y + reach.minY, at.y + reach.maxY, top, bottom);
    const from = Math.max(first, fromX, fromY);
    const to = Math.min(last, toX, toY);
    for (let coordinate = from; coordinate <= to; coordinate++) {
      const point = {
        x: at.x + step.x * coordinate,
        y: at.y + step.y * coordinate,
        depth: at.depth + step.depth * coordinate,
      };
      const reached = index + coordinate * strides[dimension];
      if (dimension > 0) {
        if (!visit(dimension - 1, point, reached)) return false;
        continue;
      }
      if (point.x < left || point.x > right || point.y < top || point.y > bottom) continue;
      points.push({ index: reached, ...point });
      if (points.length > limit) return false;
    }
    return true;
  };
  return sizes.length === 0 || visit(sizes.length - 1, origin, 0) ? points : null;
}

/**
 * The coordinates `c` for which the range `[low + step · c, high + step · c]` meets
 * `[from, to]`: all of them, none, or those between two bounds. Widened by a hair, since the
 * last dimension checks each point exactly.
 */
function along(
  step: number,
  low: number,
  high: number,
  from: number,
  to: number,
): [number, number] {
  const hair = 1e-9;
  if (Math.abs(step) < hair) {
    return low <= to && high >= from ? [-Infinity, Infinity] : [Infinity, -Infinity];
  }
  // low + step · c <= to and high + step · c >= from.
  const a = (to - low) / step;
  const b = (from - high) / step;
  const [lowest, highest] = step > 0 ? [b, a] : [a, b];
  return [Math.ceil(lowest - hair), Math.floor(highest + hair)];
}
