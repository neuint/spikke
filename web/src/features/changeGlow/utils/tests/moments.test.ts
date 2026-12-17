import { BLINK_MS, type ChangeMoments, type Changes, MAX_SYNAPSES_DRAWN } from '@domain/change';
import { noteRead, type Read } from '../moments';

const NONE: ChangeMoments = { neuron: new Map(), synapses: [], moves: [] };

/** One byte a neuron from `first` on: a neuron changed when its byte differs. */
const byByte = (before: Read, after: Read): Changes => {
  const neurons: number[] = [];
  (after.bytes ?? []).forEach((byte, at) => {
    if (before.bytes?.[at] !== byte) neurons.push(after.first + at);
  });
  return { neurons, synapses: [], moves: [] };
};

const read = (key: string, bytes: number[] | null, first = 0): Read => ({ key, first, bytes });

describe('noteRead', () => {
  it('notes the moment of each change', () => {
    const before = new Map<string, Read>();
    let moments = noteRead(NONE, before, [read('n/a', [0, 0, 0, 0, 0])], byByte, 1000);
    expect(moments.neuron.size).toBe(0);
    moments = noteRead(moments, before, [read('n/a', [0, 0, 0, 0, 9])], byByte, 2000);
    expect(moments.neuron.get(4)).toBe(2000);
    moments = noteRead(
      moments,
      before,
      [read('n/a', [0, 0, 0, 0, 9])],
      byByte,
      2000 + BLINK_MS / 2,
    );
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

  it('forgets moments past BLINK_MS and synapses past MAX_SYNAPSES_DRAWN', () => {
    const before = new Map<string, Read>();
    let moments = noteRead(NONE, before, [read('n/a', [0])], byByte, 0);
    moments = noteRead(moments, before, [read('n/a', [1])], byByte, 0);
    expect(moments.neuron.get(0)).toBe(0);
    moments = noteRead(moments, before, [read('n/a', [1])], byByte, BLINK_MS + 1);
    expect(moments.neuron.size).toBe(0);
    const many = Array.from({ length: 600 }, (_, k) => ({ source: k, target: k + 1 }));
    const moving = (): Changes => ({ neurons: [], synapses: many, moves: many });
    moments = noteRead(NONE, new Map([['e/a', read('e/a', [0])]]), [read('e/a', [0])], moving, 5);
    for (const synapses of [moments.synapses, moments.moves]) {
      expect(synapses).toHaveLength(MAX_SYNAPSES_DRAWN);
      expect(synapses[0]).toEqual({
        source: 600 - MAX_SYNAPSES_DRAWN,
        target: 601 - MAX_SYNAPSES_DRAWN,
        at: 5,
      });
    }
  });

  it('forgets everything when the key changes', () => {
    const before = new Map<string, Read>();
    let moments = noteRead(NONE, before, [read('n1/a', [0, 0])], byByte, 1000);
    moments = noteRead(moments, before, [read('n2/a', [7, 7])], byByte, 2000);
    expect(moments.neuron.size).toBe(0);
  });
});
