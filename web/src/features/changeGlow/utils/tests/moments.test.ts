import { type ChangeMoments, type Changes, FADE_MS, MAX_MOVES_DRAWN } from '@domain/change';
import { noteRead, type Read } from '../moments';

const NONE: ChangeMoments = { neuron: new Map(), synapse: new Map(), moves: [] };

/** One byte a neuron from `first` on: a neuron changed when its byte differs. */
const byByte = (before: Read, after: Read): Changes => {
  const neurons: number[] = [];
  (after.bytes ?? []).forEach((byte, at) => {
    if (before.bytes?.[at] !== byte) neurons.push(after.first + at);
  });
  return { neurons, sources: [], moves: [] };
};

const read = (key: string, bytes: number[] | null, first = 0): Read => ({ key, first, bytes });

describe('noteRead', () => {
  it('notes the moment of each change', () => {
    const before = new Map<string, Read>();
    let moments = noteRead(NONE, before, [read('n/a', [0, 0, 0, 0, 0])], byByte, 1000);
    expect(moments.neuron.size).toBe(0);
    moments = noteRead(moments, before, [read('n/a', [0, 0, 0, 0, 9])], byByte, 2000);
    expect(moments.neuron.get(4)).toBe(2000);
    moments = noteRead(moments, before, [read('n/a', [0, 0, 0, 0, 9])], byByte, 3000);
    expect(moments.neuron.get(4)).toBe(2000);
  });

  it('a piece that was not read is not compared', () => {
    const before = new Map<string, Read>();
    let moments = noteRead(NONE, before, [read('n/a', [0, 0, 0])], byByte, 1000);
    moments = noteRead(moments, before, [read('n/a', null)], byByte, 2000);
    expect(moments.neuron.size).toBe(0);
    moments = noteRead(moments, before, [read('n/a', [0, 0, 5])], byByte, 3000);
    expect([...moments.neuron.keys()]).toEqual([2]);
  });

  it('forgets moments past FADE_MS and moves past MAX_MOVES_DRAWN', () => {
    const before = new Map<string, Read>();
    let moments = noteRead(NONE, before, [read('n/a', [0])], byByte, 0);
    moments = noteRead(moments, before, [read('n/a', [1])], byByte, 0);
    expect(moments.neuron.get(0)).toBe(0);
    moments = noteRead(moments, before, [read('n/a', [1])], byByte, FADE_MS + 1);
    expect(moments.neuron.size).toBe(0);
    const moving = (): Changes => ({
      neurons: [],
      sources: [],
      moves: Array.from({ length: 600 }, (_, k) => ({ source: k, target: k + 1 })),
    });
    moments = noteRead(NONE, new Map([['e/a', read('e/a', [0])]]), [read('e/a', [0])], moving, 5);
    expect(moments.moves).toHaveLength(MAX_MOVES_DRAWN);
    expect(moments.moves[0].source).toBe(600 - MAX_MOVES_DRAWN);
  });

  it('forgets everything when the key changes', () => {
    const before = new Map<string, Read>();
    let moments = noteRead(NONE, before, [read('n1/a', [0, 0])], byByte, 1000);
    moments = noteRead(moments, before, [read('n2/a', [7, 7])], byByte, 2000);
    expect(moments.neuron.size).toBe(0);
  });
});
