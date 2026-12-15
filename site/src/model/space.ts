// The space and the record layout, as rust/src/domain/format/ has them. The calculators of the guide
// compute what spikke would, so a change to those rules needs the same change here.

export const NODE_BYTES = 17n;
export const HEADER_BYTES = 360n;
/** One inbox value, an i32: a neuron has one for each channel of the model. */
export const INBOX_VALUE_BYTES = 4n;
export const MAX_DIMENSION_SIZE = 65536;
/**
 * The sizes a header has room for. Not a limit of its own: a network has fewer than 2^64
 * neurons, so at most 63 of its dimensions can have 2 points or more.
 */
export const MAX_DIMENSIONS = 64;

export type Space = {
  /** Dimensions in use: up to the last size that isn't 1, as `Dimensions::used_sizes`. */
  used: number;
  /** The sizes of the dimensions in use, dimension 0 first. */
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
  if (parts.some(part => !/^\d+$/.test(part))) {
    throw new Error(
      "a space is sizes joined by 'x', one for each dimension, like 1000 or 64x64x16",
    );
  }
  if (parts.length > MAX_DIMENSIONS) {
    throw new Error(
      `a space of ${parts.length} dimensions: one of fewer than 2^64 nodes has at most 63 dimensions of 2 or more points, and a dimension of 1 point adds nothing, so ${MAX_DIMENSIONS} is the most a file holds`,
    );
  }
  const given = parts.map(Number);
  const bad = given.find(size => size === 0 || size > MAX_DIMENSION_SIZE);
  if (bad !== undefined) {
    throw new Error(`dimension size ${bad} is outside 1..=65536 (coordinates are 16-bit)`);
  }
  const total = given.reduce((count, size) => count * BigInt(size), 1n);
  if (total >= 1n << 64n) {
    throw new Error(
      `graph too large: the space has 2^64 nodes or more (${given.length} dimensions)`,
    );
  }
  // A trailing dimension of one point isn't a dimension: 5x6x1 is a 5 × 6 sheet.
  const used = Math.max(
    1,
    given.reduce((last, size, dimension) => (size !== 1 ? dimension + 1 : last), 0),
  );
  const sizes = given.slice(0, used);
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

/**
 * The neurons of every shard as a network file's `shards` gives them, out of `total`: a size
 * for each, or `null` for a shard that shares what the others leave (equally, in their order,
 * by the rule of `shardRange`). Throws spikke's refusal of sizes no space can hold
 * (`ranges` in `rust/src/domain/manifest/shards.rs`).
 */
export function shardRanges(total: bigint, sizes: (bigint | null)[]): [bigint, bigint][] {
  if (sizes.length === 0) throw new Error('a network has at least one shard');
  const empty = sizes.indexOf(0n);
  if (empty >= 0) {
    throw new Error(`shard ${empty} would hold no neurons: every shard holds at least 1`);
  }
  const given = sizes.reduce<bigint>((sum, size) => sum + (size ?? 0n), 0n);
  if (given > total) {
    throw new Error(`the shards hold ${given} neurons and the space has ${total}`);
  }
  const rest = total - given;
  const open = sizes.filter(size => size === null).length;
  if (open === 0 && rest !== 0n) {
    throw new Error(
      `the shards hold ${given} neurons and the space has ${total}: they must add up to it (a shard without \`neurons\` takes what is left)`,
    );
  }
  if (rest < BigInt(open)) {
    throw new Error(
      `${rest} neurons are left for ${open} shard(s) without \`neurons\`: every shard holds at least 1`,
    );
  }
  let start = 0n;
  let sharing = 0;
  return sizes.map(size => {
    let nodes = size;
    if (nodes === null) {
      const [first, end] = shardRange(rest, sharing, open);
      nodes = end - first;
      sharing += 1;
    }
    const range: [bigint, bigint] = [start, start + nodes];
    start += nodes;
    return range;
  });
}
