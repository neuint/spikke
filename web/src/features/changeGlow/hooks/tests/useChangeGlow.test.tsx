import { renderHook } from '@testing-library/react';
import { StrictMode } from 'react';
import type { Read } from '../../utils/moments';
import { useChangeGlow } from '../useChangeGlow';

const state = { nodeBytes: [0], edgeBytes: [0], to: false };
const nodes = (info: number): Read[] => [
  { key: 'n/a', first: 0, bytes: [1, 0, ...Array(15).fill(0), 1, info, ...Array(15).fill(0)] },
];
// Edges of a space of 2 nodes, one each, to node 0: version, `to` (2 bytes), 5 info bytes.
const edges = (info: number): Read[] => [
  { key: 'e/a', first: 0, bytes: [1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, info, 0, 0, 0, 0] },
];

describe('useChangeGlow', () => {
  it('notes the changes of both sections read together, in strict mode too', () => {
    const { result, rerender } = renderHook(
      ({ nodeReads, edgeReads }) =>
        useChangeGlow({ network: 'n', nodeReads, edgeReads, sizes: [2], edgesPerNode: 1, state }),
      { initialProps: { nodeReads: nodes(5), edgeReads: edges(5) }, wrapper: StrictMode },
    );
    expect(result.current.node.size).toBe(0);
    rerender({ nodeReads: nodes(6), edgeReads: edges(6) });
    expect([...result.current.node.keys()]).toEqual([1]);
    expect(result.current.edges).toEqual([{ source: 1, target: 0, at: expect.any(Number) }]);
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
      { initialProps: { nodeReads: nodes(5) } },
    );
    rerender({ nodeReads: [] });
    rerender({ nodeReads: nodes(6) });
    expect(result.current.node.size).toBe(0);
  });
});
