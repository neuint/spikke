import { type ChangeMoments, FADE_MS } from '@domain/change';
import { indexOf } from '@domain/space';
import { type Drawing, DrawingKind } from '../drawing';
import { brightness, pointGlows, runsInView } from '../glow';
import { stepsFor } from '../scene';

const NOW = 50_000;
const point = (index: number) => ({ index, x: 0, y: 0, depth: 0 });
const moments = (neurons: number[], sources: number[]): ChangeMoments => ({
  neuron: new Map(neurons.map(index => [index, NOW])),
  synapse: new Map(sources.map(index => [index, NOW])),
  moves: [],
});

describe('brightness', () => {
  it('fades linearly to nothing', () => {
    expect(brightness(1000, 1000)).toBe(1);
    expect(brightness(1000, 1000 + FADE_MS / 2)).toBe(0.5);
    expect(brightness(1000, 1000 + FADE_MS)).toBe(0);
    expect(brightness(undefined, 1000)).toBe(0);
  });
});

describe('pointGlows', () => {
  const sizes = [8, 8];
  const slice = [null, null];

  it('a neuron drawn on its own glows by itself', () => {
    const drawing: Drawing = {
      kind: DrawingKind.Neurons,
      points: [point(3), point(5)],
      radius: 2.4,
      steps: [1, 1],
    };
    expect(pointGlows(drawing, sizes, slice, moments([5], []), NOW)).toEqual([
      { neuron: 0, synapse: 0 },
      { neuron: 1, synapse: 0 },
    ]);
  });

  it('a cloud dot glows by the share of its cell that changed', () => {
    const steps = stepsFor(sizes, slice, 16);
    expect(steps).toEqual([2, 2]);
    const points = [];
    for (let y = 0; y < 8; y += 2)
      for (let x = 0; x < 8; x += 2) points.push(point(indexOf(sizes, [x, y])));
    const drawing: Drawing = { kind: DrawingKind.Cloud, points, radius: 6, steps };
    const changed = [indexOf(sizes, [2, 4]), indexOf(sizes, [3, 5])];
    const glows = pointGlows(drawing, sizes, slice, moments(changed, [changed[1]]), NOW);
    const cell = points.findIndex(p => p.index === indexOf(sizes, [2, 4]));
    expect(glows[cell]).toEqual({ neuron: 0.5, synapse: 0.25 });
    expect(glows.filter((_, at) => at !== cell).every(g => g.neuron === 0 && g.synapse === 0)).toBe(
      true,
    );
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
