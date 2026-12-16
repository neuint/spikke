import {
  changeGlowSlice,
  setNeuronBytes,
  setSynapseBytes,
  setTo,
  toggleNeuronByte,
  toggleSynapseByte,
} from '../changeGlowSlice';

const reduce = changeGlowSlice.reducer;
const range = (count: number) => Array.from({ length: count }, (_, byte) => byte);

describe('changeGlowSlice', () => {
  it('starts with everything on and toggles bytes', () => {
    const initial = reduce(undefined, { type: 'none' });
    expect(initial).toEqual({ neuronBytes: range(16), synapseBytes: range(5), to: true });
    const without = reduce(initial, toggleNeuronByte(3));
    expect(without.neuronBytes).not.toContain(3);
    expect(reduce(without, toggleNeuronByte(3)).neuronBytes).toEqual(range(16));
    expect(reduce(initial, setSynapseBytes([])).synapseBytes).toEqual([]);
    expect(reduce(initial, setNeuronBytes([5, 1, 5])).neuronBytes).toEqual([1, 5]);
    expect(reduce(initial, setTo(false)).to).toBe(false);
  });

  it('ignores bytes a record has not', () => {
    const initial = reduce(undefined, { type: 'none' });
    expect(reduce(initial, toggleNeuronByte(16))).toEqual(initial);
    expect(reduce(initial, toggleSynapseByte(1.5))).toEqual(initial);
    expect(reduce(initial, toggleSynapseByte(5))).toEqual(initial);
    expect(reduce(initial, setNeuronBytes([-1, 2, 20])).neuronBytes).toEqual([2]);
  });
});
