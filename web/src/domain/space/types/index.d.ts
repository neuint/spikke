/** Sizes of the dimensions that exist, dimension 0 first: `[64, 64, 16]`. */
export type Sizes = number[];

/** A coordinate for each dimension of the space, dimension 0 first. A space has any number. */
export type Position = number[];

/** Three rows, one column per dimension (at least three): `screen = matrix · (position − centre)`. */
export type ProjectionMatrix = [number[], number[], number[]];

/** For each dimension: the coordinate a neuron must have to be shown, or null for "any". */
export type Slice = (number | null)[];

export type Point3 = [number, number, number];
