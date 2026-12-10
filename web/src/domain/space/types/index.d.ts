/** Sizes of the dimensions that exist, dimension 0 first: `[64, 64, 16]`. */
export type Sizes = number[];

/** A position always has 5 coordinates; dimensions that don't exist are 0. */
export type Position = [number, number, number, number, number];

/** Three rows, one column per dimension: `screen = matrix · (position − centre)`. */
export type ProjectionMatrix = [number[], number[], number[]];

/** For each dimension: the coordinate a neuron must have to be shown, or null for "any". */
export type Slice = (number | null)[];

export type Point3 = [number, number, number];
