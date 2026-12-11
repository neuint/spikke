import { dispatch } from './dispatch';
import { encodeHeader } from './header';
import { plan } from './plan';
import { human, parseSize } from './sizes';
import { edgeBytes, parseSpace, positionOf, shardRange } from './space';
import { type Part, pieces } from './stitch';

const G = 1n << 30n;

describe('space', () => {
  it('counts the dimensions in use and sizes a synapse by them', () => {
    expect(parseSpace('1000')).toMatchObject({ used: 1, total: 1000n, edge: 8n });
    expect(parseSpace('64x64')).toMatchObject({ used: 2, edge: 10n });
    expect(parseSpace('7x11x13')).toMatchObject({ used: 3, total: 1001n, edge: 12n });
    expect(parseSpace('2x3x4x5x6')).toMatchObject({ used: 5, edge: 16n });
    // A trailing dimension of size 1 isn't in use; one in the middle is.
    expect(parseSpace('64x64x1').used).toBe(2);
    expect(parseSpace('64x1x16').used).toBe(3);
    expect([1, 2, 3, 4, 5].map(edgeBytes)).toEqual([8n, 10n, 12n, 14n, 16n]);
  });

  it('refuses what spikke refuses', () => {
    expect(() => parseSpace('0x4')).toThrow(/outside 1\.\.=65536/);
    expect(() => parseSpace('65537')).toThrow(/outside/);
    expect(() => parseSpace('abc')).toThrow(/sizes joined by 'x'/);
    // Any number of dimensions, while the network has fewer than 2^64 neurons.
    const six = parseSpace('2x2x2x2x2x2');
    expect([six.used, six.total, six.edge]).toEqual([6, 64n, 18n]);
    expect(parseSpace(Array(63).fill(2).join('x')).total).toBe(1n << 63n);
    expect(() => parseSpace(Array(64).fill(2).join('x'))).toThrow(/2\^64 nodes or more/);
    expect(() => parseSpace(Array(65).fill(2).join('x'))).toThrow(/at most 63 dimensions/);
    // A trailing dimension of one point isn't one.
    expect(parseSpace('5x6x1').sizes).toEqual([5, 6]);
    expect(() => parseSpace('65536x65536x65536x65536')).toThrow(/too large/);
  });

  it('turns an index into a position, dimension 0 first', () => {
    const { sizes } = parseSpace('7x11x13');
    expect(positionOf(sizes, 1000)).toEqual([6, 10, 12]);
    expect(positionOf(sizes, 77)).toEqual([0, 0, 1]);
  });

  it('cuts a network into shards without gaps', () => {
    expect([0, 1, 2].map(k => shardRange(1001n, k, 3))).toEqual([
      [0n, 333n],
      [333n, 667n],
      [667n, 1001n],
    ]);
  });
});

describe('sizes', () => {
  it('parses binary suffixes and prints decimal units', () => {
    expect(parseSize('4K')).toBe(4096n);
    expect(parseSize('16G')).toBe(16n * G);
    expect(() => parseSize('4T')).toThrow();
    expect(human(512)).toBe('512 B');
    expect(human(1000)).toBe('1.0 KB');
    expect(human(999_999)).toBe('1.0 MB');
    expect(human(116_900_000_000)).toBe('116.9 GB');
  });
});

describe('header', () => {
  it('lays out the fields of format.rs', () => {
    const header = encodeHeader(parseSpace('7x11x13'), 3n, 0, 1, '3fa9c2e17b04d6a8', 0);
    expect(String.fromCharCode(...header.bytes.slice(0, 8))).toBe('SPIKKEGR');
    expect(header.bytes[8]).toBe(6);
    expect(header.bytes.slice(16, 18)).toEqual([0xe9, 0x03]);
    expect(header.bytes[32]).toBe(17);
    expect(header.bytes[36]).toBe(12);
    // Three dimensions; their sizes after the fixed fields, then 1 for the rest of the room.
    expect(header.bytes.slice(40, 60)).toEqual([3, ...Array(19).fill(0)]);
    expect(header.bytes.slice(104, 120)).toEqual([
      7, 0, 0, 0, 11, 0, 0, 0, 13, 0, 0, 0, 1, 0, 0, 0,
    ]);
    expect(header.bytes.slice(356)).toEqual([1, 0, 0, 0]);
    expect(header.bytes.slice(72, 80)).toEqual([0xa8, 0xd6, 0x04, 0x7b, 0xe1, 0xc2, 0xa9, 0x3f]);
    expect(header.bytes.length).toBe(360);
    expect(header.bytes.slice(8, 12)).toEqual([6, 0, 0, 0]);
    // A new file: tick 0, one channel.
    expect(header.bytes.slice(80, 92)).toEqual([0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);
    const run = encodeHeader(parseSpace('7x11x13'), 3n, 0, 1, '1', 0, 258n, 3, 'ab');
    expect(run.bytes.slice(80, 92)).toEqual([2, 1, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0]);
    expect(run.bytes[96]).toBe(0xab);
    expect(() => encodeHeader(parseSpace('9'), 3n, 0, 1, '1', 0, 0n, 17)).toThrow(/1 to 16/);
    expect(encodeHeader(parseSpace('1000'), 3n, 0, 1, '1', 0).bytes[36]).toBe(8);
  });

  it('refuses an empty or misnumbered shard', () => {
    expect(() => encodeHeader(parseSpace('2'), 3n, 0, 3, '1', 0)).toThrow(/would be empty/);
    expect(() => encodeHeader(parseSpace('9'), 3n, 3, 3, '1', 0)).toThrow(/numbered from 0/);
  });
});

describe('plan', () => {
  // The cases of rust/src/plan.rs's tests, on a GPU with a 3 GiB buffer and no shared memory.
  const radeon = { maxBuffer: 3221225472n, maxBinding: 3221225472n, shared: false };
  const budgets = (gpu: bigint, ram: bigint) => ({ gpuBudget: gpu, ramBudget: ram, totalRam: 0n });

  it('keeps a small graph on the GPU', () => {
    const space = parseSpace('1000');
    const got = plan({
      nodes: space.total,
      edges: 3n,
      edge: space.edge,
      ...radeon,
      ...budgets(3n * G, 8n * G),
    });
    expect(got).toMatchObject({ tier: 'gpu', cap: 1000n, chunks: 1n });
  });

  it('rounds a ram-tier chunk down to a multiple of 4', () => {
    const space = parseSpace('10000x5000x1x1x2');
    const got = plan({
      nodes: space.total,
      edges: 3n,
      edge: space.edge,
      ...radeon,
      ...budgets(500n << 20n, 8n * G),
    });
    expect(got).toMatchObject({ tier: 'ram', cap: 8_065_968n, chunks: 13n });
  });

  it('streams from the file when the graph exceeds RAM', () => {
    const space = parseSpace('1000x1000x500x1x2');
    const got = plan({
      nodes: space.total,
      edges: 3n,
      edge: space.edge,
      ...radeon,
      ...budgets(512n << 20n, 8n * G),
    });
    expect(got).toMatchObject({ tier: 'file', cap: 8_259_552n, chunks: 122n });
  });

  it('says which budget is too small', () => {
    const space = parseSpace('1');
    const base = { nodes: 1n, edges: 3n, edge: space.edge, ...radeon };
    expect(plan({ ...base, ...budgets(10n, 8n * G) }).error).toMatch(/GPU budget/);
    expect(plan({ ...base, ...budgets(3n * G, 100n) }).error).toMatch(/RAM budget/);
  });
});

describe('dispatch', () => {
  it('spreads workgroups over a grid past the per-dimension limit', () => {
    expect(dispatch(65536, 256, 65535)).toMatchObject({
      invocations: 16384,
      groups: 64,
      x: 64,
      y: 1,
    });
    expect(dispatch(100_000_000, 256, 65535)).toMatchObject({ groups: 97657, x: 65535, y: 2 });
    expect(() => dispatch(0, 256, 65535)).toThrow();
    expect(() => dispatch(4_000_000_000, 1, 10)).toThrow(/exceed/);
  });
});

describe('stitch', () => {
  const parts: Part[] = [0, 1, 2].map(k => ({
    machine: ['fra', 'iad', 'sgp'][k],
    shard: k,
    first: 128 * k,
    count: 128,
    name: `net.${k}of3.bin`,
  }));

  it('cuts a range into one piece for each part', () => {
    expect(
      pieces(parts, 384, 100, 200).map(piece => [piece.part?.machine, piece.first, piece.count]),
    ).toEqual([
      ['fra', 100, 28],
      ['iad', 0, 128],
      ['sgp', 0, 44],
    ]);
  });

  it('leaves a gap where nobody holds the neurons', () => {
    const held = [parts[0], parts[2]];
    expect(pieces(held, 384, 100, 200).map(piece => [piece.part?.machine, piece.count])).toEqual([
      ['fra', 28],
      [undefined, 128],
      ['sgp', 44],
    ]);
  });
});
