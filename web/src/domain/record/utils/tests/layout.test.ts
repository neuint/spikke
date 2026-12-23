import { Section } from '../../enums';
import {
  edgeBytes,
  edgeFileOffset,
  edgeFrom,
  edgeToBytes,
  nodeFileOffset,
  recordBytes,
  recordFields,
  splitRecords,
} from '../layout';

describe('layout', () => {
  it('knows the record sizes of domain/format/', () => {
    expect(recordBytes(Section.Nodes, 1, 5)).toBe(17);
    expect(recordBytes(Section.Edges, 1, 5)).toBe(16);
    expect(recordBytes(Section.Inboxes, 3, 5)).toBe(12);
    expect(recordBytes(Section.Outputs, 3, 5)).toBe(4);
  });

  it('sizes an edge by the dimensions of its space', () => {
    expect([1, 2, 3, 4, 5].map(edgeToBytes)).toEqual([2, 4, 6, 8, 10]);
    expect([1, 2, 3, 4, 5].map(edgeBytes)).toEqual([8, 10, 12, 14, 16]);
    expect(recordBytes(Section.Edges, 1, 2)).toBe(10);
    // Only edges depend on the dimensions.
    expect(recordBytes(Section.Nodes, 1, 2)).toBe(17);
    expect(recordFields(Section.Edges, 1, 3).map(field => [field.from, field.to])).toEqual([
      [0, 1],
      [1, 7],
      [7, 12],
    ]);
  });

  it('covers every byte of a record with fields, in order', () => {
    for (const section of Object.values(Section)) {
      for (const dimensions of [1, 2, 3, 4, 5]) {
        const fields = recordFields(section, 2, dimensions);
        let at = 0;
        for (const field of fields) {
          expect(field.from).toBe(at);
          at = field.to;
        }
        expect(at).toBe(recordBytes(section, 2, dimensions));
      }
    }
  });

  it('finds records in a file', () => {
    expect(nodeFileOffset(0)).toBe(360);
    expect(nodeFileOffset(5)).toBe(360 + 85);
    expect(edgeFileOffset(1001, 0, 3)).toBe(360 + 1001 * 17);
    expect(edgeFileOffset(1001, 2, 3)).toBe(360 + 1001 * 17 + 24);
    expect(edgeFileOffset(1001, 2, 5)).toBe(360 + 1001 * 17 + 32);
  });

  it('derives "from" from the edge index', () => {
    expect(edgeFrom(0, 3)).toBe(0);
    expect(edgeFrom(2, 3)).toBe(0);
    expect(edgeFrom(3, 3)).toBe(1);
    expect(edgeFrom(17, 3)).toBe(5);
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
