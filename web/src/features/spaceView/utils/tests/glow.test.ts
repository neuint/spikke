import { BLINK_MS, type ChangeMoments } from '@domain/change';
import { indexOf } from '@domain/space';
import { blinkEnd, glowingNeurons, isLit, runsInView } from '../glow';

const NOW = 50_000;

describe('isLit', () => {
  it('is on at full for BLINK_MS, then off at once', () => {
    expect(isLit(1000, 1000)).toBe(true);
    expect(isLit(1000, 1000 + BLINK_MS - 1)).toBe(true);
    expect(isLit(1000, 1000 + BLINK_MS)).toBe(false);
    expect(isLit(undefined, 1000)).toBe(false);
  });
});

describe('blinkEnd', () => {
  it('ends BLINK_MS after the newest change of any kind', () => {
    const moments: ChangeMoments = {
      neuron: new Map([[1, NOW - 100]]),
      synapses: [{ source: 2, target: 5, at: NOW - 50 }],
      moves: [{ source: 3, target: 4, at: NOW }],
    };
    expect(blinkEnd(moments)).toBe(NOW + BLINK_MS);
  });
});

describe('glowingNeurons', () => {
  const sizes = [8, 8];
  const flat = [null, null];

  it('marks each neuron whose own record changed, newest first, at most the limit', () => {
    const moments: ChangeMoments = {
      neuron: new Map([
        [3, NOW - 100],
        [5, NOW],
        [9, NOW - 50],
      ]),
      synapses: [{ source: 1, target: 2, at: NOW }],
      moves: [],
    };
    expect(glowingNeurons(moments, sizes, flat, NOW, 2)).toEqual([5, 9]);
  });

  it('leaves out what blinked already and what is off the slice', () => {
    const onSlice = indexOf(sizes, [2, 4]);
    const offSlice = indexOf(sizes, [2, 5]);
    const moments: ChangeMoments = {
      neuron: new Map([
        [onSlice, NOW],
        [offSlice, NOW],
        [0, NOW - BLINK_MS],
      ]),
      synapses: [],
      moves: [],
    };
    expect(glowingNeurons(moments, sizes, [null, 4], NOW, 10)).toEqual([onSlice]);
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
