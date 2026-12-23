import {
  changeGlowSlice,
  setEdgeBytes,
  setNodeBytes,
  setTo,
  toggleEdgeByte,
  toggleNodeByte,
} from '../changeGlowSlice';

const reduce = changeGlowSlice.reducer;
const range = (count: number) => Array.from({ length: count }, (_, byte) => byte);

describe('changeGlowSlice', () => {
  it('starts with everything on and toggles bytes', () => {
    const initial = reduce(undefined, { type: 'none' });
    expect(initial).toEqual({ nodeBytes: range(16), edgeBytes: range(5), to: true });
    const without = reduce(initial, toggleNodeByte(3));
    expect(without.nodeBytes).not.toContain(3);
    expect(reduce(without, toggleNodeByte(3)).nodeBytes).toEqual(range(16));
    expect(reduce(initial, setEdgeBytes([])).edgeBytes).toEqual([]);
    expect(reduce(initial, setNodeBytes([5, 1, 5])).nodeBytes).toEqual([1, 5]);
    expect(reduce(initial, setTo(false)).to).toBe(false);
  });

  it('ignores bytes a record has not', () => {
    const initial = reduce(undefined, { type: 'none' });
    expect(reduce(initial, toggleNodeByte(16))).toEqual(initial);
    expect(reduce(initial, toggleEdgeByte(1.5))).toEqual(initial);
    expect(reduce(initial, toggleEdgeByte(5))).toEqual(initial);
    expect(reduce(initial, setNodeBytes([-1, 2, 20])).nodeBytes).toEqual([2]);
  });
});
