import { changedNeurons, changedSynapses } from '../compare';

/** A node record: version 1, then 16 info bytes, all `fill`. */
const node = (fill: number) => [1, ...Array(16).fill(fill)];

/** A synapse record of a space of two dimensions: version, `to` as two u16, 5 info bytes. */
const edge = (x: number, y: number, info: number[] = [0, 0, 0, 0, 0]) => [
  1,
  x & 255,
  x >> 8,
  y & 255,
  y >> 8,
  ...info,
];

describe('changedNeurons', () => {
  it('finds the neurons whose selected info bytes changed', () => {
    const before = [...node(0), ...node(0)];
    const after = [...node(0), ...node(0)];
    after[3] = 7; // neuron 10, info byte 2
    after[17 + 10] = 7; // neuron 11, info byte 9
    expect(changedNeurons(before, after, 10, [2])).toEqual([10]);
    expect(changedNeurons(before, after, 10, [2, 9])).toEqual([10, 11]);
    expect(changedNeurons(before, after, 10, [])).toEqual([]);
    const versionOnly = [...node(0), ...node(0)];
    versionOnly[0] = 9;
    expect(changedNeurons(before, versionOnly, 10, [0, 1, 2])).toEqual([]);
  });

  it('compares only the records both reads have', () => {
    const before = [...node(0), ...node(0)];
    const after = [...node(0), ...node(5)].slice(0, 17 + 16);
    expect(changedNeurons(before, after, 0, [0, 1, 2, 3])).toEqual([]);
  });
});

describe('changedSynapses', () => {
  const sizes = [4, 4];

  it('finds the sources of synapses whose selected info bytes changed', () => {
    const before = [...edge(0, 0), ...edge(0, 0), ...edge(0, 0), ...edge(0, 0)];
    const after = [
      ...edge(0, 0),
      ...edge(0, 0, [0, 0, 0, 0, 3]),
      ...edge(0, 0, [3]),
      ...edge(0, 0),
    ];
    expect(changedSynapses(before, after, 6, sizes, 2, [0, 4], false).sources).toEqual([6, 7]);
    expect(changedSynapses(before, after, 6, sizes, 2, [0], false).sources).toEqual([7]);
  });

  it('finds the moves of synapses whose to changed', () => {
    const before = [...edge(0, 0), ...edge(0, 0), ...edge(0, 0), ...edge(1, 2)];
    const after = [...edge(0, 0), ...edge(0, 0), ...edge(0, 0), ...edge(3, 1)];
    expect(changedSynapses(before, after, 6, sizes, 2, [], true)).toEqual({
      sources: [],
      moves: [{ source: 7, target: 3 + 1 * 4 }],
    });
    expect(changedSynapses(before, after, 6, sizes, 2, [], false).moves).toEqual([]);
  });

  it('a target outside the space is no move', () => {
    const before = [...edge(1, 2)];
    const after = [...edge(9, 0)];
    expect(changedSynapses(before, after, 0, sizes, 1, [], true).moves).toEqual([]);
  });
});
