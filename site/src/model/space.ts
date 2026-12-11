// The space and the record layout, as rust/src/format.rs has them. The calculators of the guide
// compute what spikke would, so a change to those rules needs the same change here.

export const NODE_BYTES = 17n;
export const HEADER_BYTES = 104n;
/** One inbox value, an i32: a neuron has one for each channel of the model. */
export const INBOX_VALUE_BYTES = 4n;
export const MAX_DIMENSION_SIZE = 65536;

export type Space = {
  /** Dimensions in use: up to the last size that isn't 1, as `Dimensions::used_sizes`. */
  used: number;
  /** All 5 sizes; the dimensions not given are 1. */
  sizes: number[];
  /** Neurons in the space. */
  total: bigint;
  /** Bytes of a synapse record in this space. */
  edge: bigint;
};

/** A synapse record: version byte, a u16 of its target for each dimension in use, 5 info bytes. */
export function edgeBytes(used: number): bigint {
  return BigInt(6 + 2 * used);
}

/** Parses `SPACE`, like `1000` or `64x64x16`, with the errors spikke gives. */
export function parseSpace(text: string): Space {
  const parts = text.trim().split(/x/i);
  if (parts.length > 5 || parts.some(part => !/^\d+$/.test(part))) {
    throw new Error("a space is 1 to 5 sizes joined by 'x', like 1000 or 64x64x16");
  }
  const given = parts.map(Number);
  const bad = given.find(size => size === 0 || size > MAX_DIMENSION_SIZE);
  if (bad !== undefined) {
    throw new Error(`dimension size ${bad} is outside 1..=65536 (coordinates are 16-bit)`);
  }
  const sizes = [...given, 1, 1, 1, 1, 1].slice(0, 5);
  const total = sizes.reduce((count, size) => count * BigInt(size), 1n);
  if (total >= 1n << 64n) throw new Error('graph too large: the space has over 2^64 nodes');
  const used = Math.max(
    1,
    sizes.reduce((last, size, dimension) => (size !== 1 ? dimension + 1 : last), 0),
  );
  return { used, sizes, total, edge: edgeBytes(used) };
}

/** Position of neuron `index`: its digits in mixed radix, dimension 0 the least significant. */
export function positionOf(sizes: number[], index: bigint | number): number[] {
  let rest = BigInt(index);
  return sizes.map(size => {
    const coordinate = Number(rest % BigInt(size));
    rest /= BigInt(size);
    return coordinate;
  });
}

/** The neurons shard `k` of `n` holds, out of `total`: `[first, end)`. */
export function shardRange(total: bigint, k: number, n: number): [bigint, bigint] {
  return [(total * BigInt(k)) / BigInt(n), (total * BigInt(k + 1)) / BigInt(n)];
}
