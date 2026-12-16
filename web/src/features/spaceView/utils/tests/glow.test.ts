import { type ChangeMoments, FADE_MS } from '@domain/change';
import { indexOf } from '@domain/space';
import { brightness, glowingNeurons, runsInView } from '../glow';

const NOW = 50_000;

describe('brightness', () => {
  it('fades linearly to nothing', () => {
    expect(brightness(1000, 1000)).toBe(1);
    expect(brightness(1000, 1000 + FADE_MS / 2)).toBe(0.5);
    expect(brightness(1000, 1000 + FADE_MS)).toBe(0);
    expect(brightness(undefined, 1000)).toBe(0);
  });
});

describe('glowingNeurons', () => {
  const sizes = [8, 8];
  const flat = [null, null];

  it('glows each changed neuron by itself, newest first, at most the limit', () => {
    const moments: ChangeMoments = {
      neuron: new Map([
        [3, NOW - 100],
        [5, NOW],
        [9, NOW - 50],
      ]),
      synapse: new Map([[5, NOW - FADE_MS / 2]]),
      moves: [],
    };
    expect(glowingNeurons(moments, sizes, flat, NOW, 2)).toEqual([
      { index: 5, neuron: 1, synapse: 0.5 },
      { index: 9, neuron: brightness(NOW - 50, NOW), synapse: 0 },
    ]);
  });

  it('leaves out what faded and what is off the slice', () => {
    const onSlice = indexOf(sizes, [2, 4]);
    const offSlice = indexOf(sizes, [2, 5]);
    const moments: ChangeMoments = {
      neuron: new Map([
        [onSlice, NOW],
        [offSlice, NOW],
        [0, NOW - FADE_MS - 1],
      ]),
      synapse: new Map(),
      moves: [],
    };
    expect(glowingNeurons(moments, sizes, [null, 4], NOW, 10).map(glow => glow.index)).toEqual([
      onSlice,
    ]);
  });
});

describe('runsInView', () => {
  it('joins consecutive indices and puts the run nearest to the centre first', () => {
    const at = (index: number, x: number) => ({ index, x, y: 0, depth: 0 });
    const points = [at(11, 90), at(3, 0), at(10, 100), at(4, 5), at(12, 50)];
    expect(runsInView(points, { x: 60, y: 0 })).toEqual([
      { first: 10, end: 13 },
      { first: 3, end: 5 },
    ]);
  });
});
