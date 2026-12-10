import { MAX_DIMENSIONS } from '../constants';
import type { Position, Sizes } from '../types';

/** Number of neurons in the space. Exact up to 2^53. */
export function nodeCount(sizes: Sizes): number {
  return sizes.reduce((total, size) => total * size, 1);
}

/** Position of neuron `index`: mixed radix, dimension 0 least significant, as in format.rs. */
export function positionOf(sizes: Sizes, index: number): Position {
  const position: Position = [0, 0, 0, 0, 0];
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
  for (let dimension = 0; dimension < MAX_DIMENSIONS; dimension++) {
    const size = sizes[dimension] ?? 1;
    if (position[dimension] < 0 || position[dimension] >= size) return false;
  }
  return true;
}

/** "(1, 2, 3)": only the dimensions that exist. */
export function formatPosition(sizes: Sizes, position: Position): string {
  return `(${position.slice(0, sizes.length).join(', ')})`;
}
