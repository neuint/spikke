import { decodeEdge, decodeNode, readI32, readU16, readU32 } from '../decode';

describe('decode', () => {
  it('reads little-endian integers', () => {
    expect(readU16([0x34, 0x12], 0)).toBe(0x1234);
    expect(readU32([0xff, 0xff, 0xff, 0xff], 0)).toBe(4294967295);
    expect(readI32([0xfd, 0xff, 0xff, 0xff], 0)).toBe(-3);
  });

  it('decodes a node record', () => {
    const record = [3, ...Array.from({ length: 16 }, (_, i) => i)];
    const node = decodeNode(record);
    expect(node.version).toBe(3);
    expect(node.info).toHaveLength(16);
    expect(node.info[15]).toBe(15);
  });

  it('decodes an edge record', () => {
    // version 2, to = (1, 258, 0, 65535, 4), info = aa bb cc dd ee
    const record = [2, 1, 0, 2, 1, 0, 0, 0xff, 0xff, 4, 0, 0xaa, 0xbb, 0xcc, 0xdd, 0xee];
    const edge = decodeEdge(record);
    expect(edge.version).toBe(2);
    expect(edge.to).toEqual([1, 258, 0, 65535, 4]);
    expect(edge.info).toEqual([0xaa, 0xbb, 0xcc, 0xdd, 0xee]);
  });

  it('decodes the shorter edge record of a space with fewer dimensions', () => {
    // 2 dimensions: version 7, to = (258, 3), info = 01 02 03 04 05
    const edge = decodeEdge([7, 2, 1, 3, 0, 1, 2, 3, 4, 5]);
    expect(edge.version).toBe(7);
    expect(edge.to).toEqual([258, 3]);
    expect(edge.info).toEqual([1, 2, 3, 4, 5]);

    // 1 dimension: 8 bytes.
    expect(decodeEdge([0, 9, 0, 1, 2, 3, 4, 5]).to).toEqual([9]);
  });
});
