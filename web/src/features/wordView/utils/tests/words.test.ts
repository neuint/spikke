import { FieldKind, recordFields, Section } from '@domain/record';
import {
  changedBytes,
  describeWord,
  listWindow,
  neuronOf,
  scrollHeight,
  scrollTopOf,
  wordAt,
  wordCount,
  wordRange,
} from '../words';

const NONE: ReadonlySet<number> = new Set();

describe('words of a section', () => {
  it('counts them, the last one partial', () => {
    expect(wordCount(4, 17)).toBe(17);
    expect(wordCount(1, 17)).toBe(5);
    expect(wordCount(10, 4)).toBe(10);
    expect(wordCount(0, 17)).toBe(0);
  });

  it('reads two blocks of words from the records that hold them', () => {
    // Words 64..192 of neuron records are bytes 256..768: records 15 (bytes 255..272) to 45.
    expect(wordRange(70, 17, 1000)).toEqual({
      firstWord: 64,
      firstRecord: 15,
      records: 31,
      skip: 1,
    });
    expect(wordRange(0, 17, 1000)).toEqual({ firstWord: 0, firstRecord: 0, records: 31, skip: 0 });
    // Never past the end of the section.
    expect(wordRange(64, 4, 100)).toEqual({ firstWord: 64, firstRecord: 64, records: 36, skip: 0 });
    expect(wordRange(640, 4, 100).records).toBe(0);
    expect(wordRange(5, 0, 100).records).toBe(0);
  });

  it('cuts a word out of the bytes that were read, with what each byte is', () => {
    const fields = recordFields(Section.Neurons, 1, 3);
    // Records 15 and 16 of the neurons: bytes 255..289 of the section.
    const bytes = Array.from({ length: 34 }, (_, k) => k + 1);
    const word = wordAt(67, bytes, 255, 17, fields, new Set([271]));
    // Word 67 is bytes 268..272: the last 4 of record 15... and none of record 16.
    expect(word?.bytes.map(byte => byte.value)).toEqual([14, 15, 16, 17]);
    expect(word?.bytes.map(byte => byte.changed)).toEqual([false, false, false, true]);
    expect([word?.firstRecord, word?.lastRecord]).toEqual([15, 15]);
    expect(word?.value).toBe(14 + 15 * 2 ** 8 + 16 * 2 ** 16 + 17 * 2 ** 24);
    // Word 68 starts record 16: its version byte, then info.
    const next = wordAt(68, bytes, 255, 17, fields, NONE);
    expect(next?.bytes.map(byte => byte.kind)).toEqual([
      FieldKind.Version,
      FieldKind.Info,
      FieldKind.Info,
      FieldKind.Info,
    ]);
    expect(next?.bytes.map(byte => byte.starts)).toEqual([true, false, false, false]);
    // Word 63 ends record 14 and starts record 15, but its first byte wasn't read.
    expect(wordAt(63, bytes, 255, 17, fields, NONE)).toBeUndefined();
    expect(wordAt(80, bytes, 255, 17, fields, NONE)).toBeUndefined();
    // The last word of a section may have fewer than 4 bytes.
    const last = wordAt(
      4,
      [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 0xff],
      0,
      17,
      fields,
      NONE,
    );
    expect(last?.bytes).toHaveLength(1);
    expect(last?.value).toBe(0xff);
    // A value with the top bit set is not negative.
    expect(wordAt(0, [0, 0, 0, 0x80], 0, 4, recordFields(Section.Outputs, 1, 3), NONE)?.value).toBe(
      0x80000000,
    );
  });

  it('says what a word holds', () => {
    const neurons = recordFields(Section.Neurons, 1, 3);
    const bytes = Array.from({ length: 40 }, () => 0);
    const word = (index: number) => wordAt(index, bytes, 0, 17, neurons, NONE);
    expect(describeWord(word(0) as never, Section.Neurons, 3)).toBe('neuron 0');
    expect(describeWord(word(4) as never, Section.Neurons, 3)).toBe('neurons 0–1');
    const synapses = recordFields(Section.Synapses, 1, 2);
    const synapse = (index: number) => wordAt(index, bytes, 0, 10, synapses, NONE);
    expect(describeWord(synapse(0) as never, Section.Synapses, 3)).toBe('synapse 0 of neuron 0');
    expect(describeWord(synapse(2) as never, Section.Synapses, 3)).toBe(
      'synapses 0 of neuron 0 and 1 of neuron 0',
    );
    expect(describeWord(synapse(8) as never, Section.Synapses, 3)).toBe('synapse 0 of neuron 1');
    expect(neuronOf(Section.Synapses, 7, 3)).toBe(2);
    expect(neuronOf(Section.Inboxes, 7, 3)).toBe(7);
  });

  it('finds the bytes that changed between two reads', () => {
    const before = { first: 100, bytes: [1, 2, 3, 4, 5, 6] };
    expect(changedBytes(null, before)).toEqual([]);
    expect(changedBytes(before, { first: 100, bytes: [1, 9, 3, 4, 5, 7] })).toEqual([101, 105]);
    // Another range: only the bytes both hold are compared.
    expect(changedBytes(before, { first: 104, bytes: [5, 0, 7, 8] })).toEqual([105]);
    expect(changedBytes(before, { first: 200, bytes: [9, 9] })).toEqual([]);
  });
});

describe('a list that draws only the rows in view', () => {
  it('scrolls a short list by pixels', () => {
    expect(scrollHeight(100, 24, 6_000_000)).toBe(2400);
    expect(listWindow(0, 100, 24, 480, 6_000_000)).toEqual({ first: 0, count: 21, shift: -0 });
    expect(listWindow(250, 100, 24, 480, 6_000_000)).toEqual({ first: 10, count: 21, shift: -10 });
    // At the end: the last 20 rows, and nothing past them.
    expect(listWindow(1920, 100, 24, 480, 6_000_000)).toEqual({ first: 80, count: 20, shift: -0 });
    expect(listWindow(0, 3, 24, 480, 6_000_000)).toEqual({ first: 0, count: 3, shift: -0 });
    expect(scrollTopOf(10, 100, 24, 480, 6_000_000)).toBe(240);
    expect(scrollTopOf(95, 100, 24, 480, 6_000_000)).toBe(1920);
  });

  it('scrolls a list taller than a browser can make by its share', () => {
    const total = 4_000_000_000;
    expect(scrollHeight(total, 24, 6_000_000)).toBe(6_000_000);
    expect(listWindow(0, total, 24, 480, 6_000_000).first).toBe(0);
    const end = listWindow(6_000_000 - 480, total, 24, 480, 6_000_000);
    expect(end).toEqual({ first: total - 20, count: 20, shift: 0 });
    const middle = listWindow((6_000_000 - 480) / 2, total, 24, 480, 6_000_000);
    expect(middle.first).toBe((total - 20) / 2);
    // Going to a row puts the bar where that row is, as nearly as pixels can say.
    const top = scrollTopOf(1_000_000_000, total, 24, 480, 6_000_000);
    expect(top / (6_000_000 - 480)).toBeCloseTo(0.25, 6);
  });
});
