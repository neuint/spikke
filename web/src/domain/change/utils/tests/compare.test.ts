import { changedEdges, changedNodes } from '../compare';

/** A node record: version 1, then 16 info bytes, all `fill`. */
const node = (fill: number) => [1, ...Array(16).fill(fill)];

/** An edge record of a space of two dimensions: version, `to` as two u16, 5 info bytes. */
const edge = (x: number, y: number, info: number[] = [0, 0, 0, 0, 0]) => [
  1,
  x & 255,
  x >> 8,
  y & 255,
  y >> 8,
  ...info,
];

describe('changedNodes', () => {
  it('finds the nodes whose selected info bytes changed', () => {
    const before = [...node(0), ...node(0)];
    const after = [...node(0), ...node(0)];
    after[3] = 7; // node 10, info byte 2
    after[17 + 10] = 7; // node 11, info byte 9
    expect(changedNodes(before, after, 10, [2])).toEqual([10]);
    expect(changedNodes(before, after, 10, [2, 9])).toEqual([10, 11]);
    expect(changedNodes(before, after, 10, [])).toEqual([]);
    const versionOnly = [...node(0), ...node(0)];
    versionOnly[0] = 9;
    expect(changedNodes(before, versionOnly, 10, [0, 1, 2])).toEqual([]);
  });

  it('compares only the records both reads have', () => {
    const before = [...node(0), ...node(0)];
    const after = [...node(0), ...node(5)].slice(0, 17 + 16);
    expect(changedNodes(before, after, 0, [0, 1, 2, 3])).toEqual([]);
  });
});

describe('changedEdges', () => {
  const sizes = [4, 4];

  it('finds the edges whose selected info bytes changed, to where they lead', () => {
    const before = [...edge(0, 0), ...edge(0, 0), ...edge(1, 0), ...edge(2, 3)];
    const after = [
      ...edge(0, 0),
      ...edge(0, 0, [0, 0, 0, 0, 3]),
      ...edge(1, 0, [3, 0, 0, 0, 0]),
      ...edge(2, 3, [3, 0, 0, 0, 0]),
    ];
    expect(changedEdges(before, after, 6, sizes, 2, [0, 4], false).edges).toEqual([
      { source: 6, target: 0 },
      { source: 7, target: 1 },
      { source: 7, target: 2 + 3 * 4 },
    ]);
    expect(changedEdges(before, after, 6, sizes, 2, [4], false).edges).toEqual([
      { source: 6, target: 0 },
    ]);
  });

  it('finds the moves of edges whose to changed', () => {
    const before = [...edge(0, 0), ...edge(0, 0), ...edge(0, 0), ...edge(1, 2)];
    const after = [...edge(0, 0), ...edge(0, 0), ...edge(0, 0), ...edge(3, 1)];
    expect(changedEdges(before, after, 6, sizes, 2, [], true)).toEqual({
      edges: [],
      moves: [{ source: 7, target: 3 + 1 * 4 }],
    });
    expect(changedEdges(before, after, 6, sizes, 2, [], false).moves).toEqual([]);
  });

  it('an edge whose target is outside the space is left out', () => {
    const before = [...edge(1, 2)];
    const after = [...edge(9, 0)];
    expect(changedEdges(before, after, 0, sizes, 1, [], true).moves).toEqual([]);
    const changed = [...edge(9, 0, [1, 0, 0, 0, 0])];
    expect(changedEdges(after, changed, 0, sizes, 1, [0], false).edges).toEqual([]);
  });
});
