import { Section } from '../../enums';
import {
  neuronFileOffset,
  recordBytes,
  recordFields,
  splitRecords,
  synapseFileOffset,
  synapseFrom,
} from '../layout';

describe('layout', () => {
  it('knows the record sizes of format.rs', () => {
    expect(recordBytes(Section.Neurons, 1)).toBe(17);
    expect(recordBytes(Section.Synapses, 1)).toBe(16);
    expect(recordBytes(Section.Inboxes, 3)).toBe(12);
    expect(recordBytes(Section.Outputs, 3)).toBe(4);
  });

  it('covers every byte of a record with fields, in order', () => {
    for (const section of Object.values(Section)) {
      const fields = recordFields(section, 2);
      let at = 0;
      for (const field of fields) {
        expect(field.from).toBe(at);
        at = field.to;
      }
      expect(at).toBe(recordBytes(section, 2));
    }
  });

  it('finds records in a file', () => {
    expect(neuronFileOffset(0)).toBe(80);
    expect(neuronFileOffset(5)).toBe(80 + 85);
    expect(synapseFileOffset(1001, 0)).toBe(80 + 1001 * 17);
    expect(synapseFileOffset(1001, 2)).toBe(80 + 1001 * 17 + 32);
  });

  it('derives "from" from the synapse index', () => {
    expect(synapseFrom(0, 3)).toBe(0);
    expect(synapseFrom(2, 3)).toBe(0);
    expect(synapseFrom(3, 3)).toBe(1);
    expect(synapseFrom(17, 3)).toBe(5);
  });

  it('splits nothing when records have no size', () => {
    expect(splitRecords([1, 2, 3], 0)).toEqual([]);
  });

  it('splits a range into whole records', () => {
    expect(splitRecords([1, 2, 3, 4, 5], 2)).toEqual([
      [1, 2],
      [3, 4],
    ]);
  });
});
