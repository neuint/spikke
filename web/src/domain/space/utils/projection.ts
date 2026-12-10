import { MAX_DIMENSIONS } from '../constants';
import type { Point3, Position, ProjectionMatrix, Sizes, Slice } from '../types';

/**
 * The matrix that shows dimensions 0, 1, 2 and turns dimension 3 into dimension 0 and dimension 4
 * into dimension 1 by `angle` radians. Angle 0 simply drops dimensions 3 and 4.
 */
export function projectionMatrix(dimensions: number, angle: number): ProjectionMatrix {
  const first = dimensions > 3 ? angle : 0;
  const second = dimensions > 4 ? angle * 0.7 : 0;
  return [
    [Math.cos(first), 0, 0, -Math.sin(first), 0],
    [0, Math.cos(second), 0, 0, -Math.sin(second)],
    [0, 0, 1, 0, 0],
  ];
}

/** `matrix · (position − centre of the space)`. */
export function project(matrix: ProjectionMatrix, sizes: Sizes, position: Position): Point3 {
  const point: Point3 = [0, 0, 0];
  for (let dimension = 0; dimension < MAX_DIMENSIONS; dimension++) {
    const size = sizes[dimension] ?? 1;
    const centred = position[dimension] - (size - 1) / 2;
    point[0] += matrix[0][dimension] * centred;
    point[1] += matrix[1][dimension] * centred;
    point[2] += matrix[2][dimension] * centred;
  }
  return point;
}

export function isOnSlice(position: Position, slice: Slice): boolean {
  return slice.every((wanted, dimension) => wanted === null || position[dimension] === wanted);
}
