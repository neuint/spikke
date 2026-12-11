import { decodeNeuron, decodeSynapse, readI32, readU16, readU32 } from '../decode';

describe('decode', () => {
  it('reads little-endian integers', () => {
    expect(readU16([0x34, 0x12], 0)).toBe(0x1234);
    expect(readU32([0xff, 0xff, 0xff, 0xff], 0)).toBe(4294967295);
    expect(readI32([0xfd, 0xff, 0xff, 0xff], 0)).toBe(-3);
  });

  it('decodes a neuron record', () => {
    const record = [3, ...Array.from({ length: 16 }, (_, i) => i)];
    const neuron = decodeNeuron(record);
    expect(neuron.version).toBe(3);
    expect(neuron.info).toHaveLength(16);
    expect(neuron.info[15]).toBe(15);
  });

  it('decodes a synapse record', () => {
    // version 2, to = (1, 258, 0, 65535, 4), info = aa bb cc dd ee
    const record = [2, 1, 0, 2, 1, 0, 0, 0xff, 0xff, 4, 0, 0xaa, 0xbb, 0xcc, 0xdd, 0xee];
    const synapse = decodeSynapse(record);
    expect(synapse.version).toBe(2);
    expect(synapse.to).toEqual([1, 258, 0, 65535, 4]);
    expect(synapse.info).toEqual([0xaa, 0xbb, 0xcc, 0xdd, 0xee]);
  });

  it('decodes the shorter synapse record of a space with fewer dimensions', () => {
    // 2 dimensions: version 7, to = (258, 3), info = 01 02 03 04 05
    const synapse = decodeSynapse([7, 2, 1, 3, 0, 1, 2, 3, 4, 5]);
    expect(synapse.version).toBe(7);
    expect(synapse.to).toEqual([258, 3, 0, 0, 0]);
    expect(synapse.info).toEqual([1, 2, 3, 4, 5]);

    // 1 dimension: 8 bytes.
    expect(decodeSynapse([0, 9, 0, 1, 2, 3, 4, 5]).to).toEqual([9, 0, 0, 0, 0]);
  });
});
