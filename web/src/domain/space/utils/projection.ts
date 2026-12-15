import { SHOWN_DIMENSIONS } from '../constants';
import type { Point3, Position, ProjectionMatrix, Sizes, Slice } from '../types';

/** Each hidden dimension is turned by this much less than the one before it. */
const TURN_FALLOFF = 0.7;

/**
 * The matrix that shows dimensions 0, 1, 2 and turns every dimension past them into one of the
 * three: dimension 3 into dimension 0, 4 into 1, 5 into 2, 6 into 0 again and so on, the first by
 * `angle` radians and each next one by 0.7 of the one before, so that no two of them fall on top
 * of each other. Angle 0 simply drops the hidden dimensions.
 */
export function projectionMatrix(dimensions: number, angle: number): ProjectionMatrix {
  const columns = Math.max(SHOWN_DIMENSIONS, dimensions);
  const matrix: ProjectionMatrix = [[], [], []];
  for (let axis = 0; axis < SHOWN_DIMENSIONS; axis++) {
    matrix[axis] = Array.from({ length: columns }, (_, dimension) => (dimension === axis ? 1 : 0));
  }
  for (let dimension = SHOWN_DIMENSIONS; dimension < dimensions; dimension++) {
    const hidden = dimension - SHOWN_DIMENSIONS;
    const axis = hidden % SHOWN_DIMENSIONS;
    const turn = angle * TURN_FALLOFF ** hidden;
    // The axis gives way to the first hidden dimension turned into it.
    if (hidden < SHOWN_DIMENSIONS) matrix[axis][axis] = Math.cos(turn);
    matrix[axis][dimension] = -Math.sin(turn);
  }
  return matrix;
}

/** `matrix · (position − centre of the space)`. */
export function project(matrix: ProjectionMatrix, sizes: Sizes, position: Position): Point3 {
  const point: Point3 = [0, 0, 0];
  for (let dimension = 0; dimension < sizes.length; dimension++) {
    const centred = (position[dimension] ?? 0) - (sizes[dimension] - 1) / 2;
    point[0] += matrix[0][dimension] * centred;
    point[1] += matrix[1][dimension] * centred;
    point[2] += matrix[2][dimension] * centred;
  }
  return point;
}

export function isOnSlice(position: Position, slice: Slice): boolean {
  return slice.every((wanted, dimension) => wanted === null || position[dimension] === wanted);
}
