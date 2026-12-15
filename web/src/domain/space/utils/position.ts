import type { Position, Sizes } from '../types';

/** Number of neurons in the space. Exact up to 2^53. */
export function nodeCount(sizes: Sizes): number {
  return sizes.reduce((total, size) => total * size, 1);
}

/** Position of neuron `index`: mixed radix, dimension 0 least significant, as in domain/format/. */
export function positionOf(sizes: Sizes, index: number): Position {
  const position: Position = sizes.map(() => 0);
  let rest = index;
  for (let dimension = 0; dimension < sizes.length; dimension++) {
    position[dimension] = rest % sizes[dimension];
    rest = Math.floor(rest / sizes[dimension]);
  }
  return position;
}

/** The inverse of `positionOf`. */
export function indexOf(sizes: Sizes, position: Position): number {
  let index = 0;
  for (let dimension = sizes.length - 1; dimension >= 0; dimension--) {
    index = index * sizes[dimension] + position[dimension];
  }
  return index;
}

export function isInside(sizes: Sizes, position: Position): boolean {
  // A coordinate past the space's dimensions is inside only when it is 0.
  return position.every((coordinate, dimension) => {
    return coordinate >= 0 && coordinate < (sizes[dimension] ?? 1);
  });
}

/** "(1, 2, 3)": only the dimensions that exist. */
export function formatPosition(sizes: Sizes, position: Position): string {
  return `(${position.slice(0, sizes.length).join(', ')})`;
}
