import { renderHook } from '@testing-library/react';
import { StrictMode } from 'react';
import type { Read } from '../../utils/moments';
import { useChangeGlow } from '../useChangeGlow';

const state = { neuronBytes: [0], synapseBytes: [0], to: false };
const neurons = (info: number): Read[] => [
  { key: 'n/a', first: 0, bytes: [1, 0, ...Array(15).fill(0), 1, info, ...Array(15).fill(0)] },
];
// Synapses of a space of 2 neurons, one each, to neuron 0: version, `to` (2 bytes), 5 info bytes.
const synapses = (info: number): Read[] => [
  { key: 'e/a', first: 0, bytes: [1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, info, 0, 0, 0, 0] },
];

describe('useChangeGlow', () => {
  it('notes the changes of both sections read together, in strict mode too', () => {
    const { result, rerender } = renderHook(
      ({ nodeReads, edgeReads }) =>
        useChangeGlow({ network: 'n', nodeReads, edgeReads, sizes: [2], edgesPerNode: 1, state }),
      { initialProps: { nodeReads: neurons(5), edgeReads: synapses(5) }, wrapper: StrictMode },
    );
    expect(result.current.neuron.size).toBe(0);
    rerender({ nodeReads: neurons(6), edgeReads: synapses(6) });
    expect([...result.current.neuron.keys()]).toEqual([1]);
    expect(result.current.synapses).toEqual([{ source: 1, target: 0, at: expect.any(Number) }]);
  });

  it('compares nothing across a pause in the reads', () => {
    const { result, rerender } = renderHook(
      ({ nodeReads }) =>
        useChangeGlow({
          network: 'n',
          nodeReads,
          edgeReads: [],
          sizes: [2],
          edgesPerNode: 1,
          state,
        }),
      { initialProps: { nodeReads: neurons(5) } },
    );
    rerender({ nodeReads: [] });
    rerender({ nodeReads: neurons(6) });
    expect(result.current.neuron.size).toBe(0);
  });
});
