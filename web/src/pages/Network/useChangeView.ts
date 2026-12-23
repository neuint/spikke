import { useAppDispatch, useAppSelector } from '@core';
import type { Network } from '@domain/network';
import {
  selectChangeGlow,
  setEdgeBytes,
  setNodeBytes,
  setTo,
  toggleEdgeByte,
  toggleNodeByte,
  useChangeGlow,
} from '@features/changeGlow';
import type { NodeRange } from '@features/spaceView';
import { useCallback, useState } from 'react';
import { useChangeReads } from './useChangeReads';

/**
 * The change glow of the space: which bytes the user watches, the moments nodes and edges
 * changed, read from the parts that run, and the nodes in view that the canvas reports.
 */
export function useChangeView(
  network: Network | undefined,
  networkKey: string,
  showsSpace: boolean,
) {
  const dispatch = useAppDispatch();
  const state = useAppSelector(selectChangeGlow);
  const [inView, setInView] = useState<NodeRange[] | null>(null);
  const { nodeReads, edgeReads, status } = useChangeReads(network, showsSpace, state, inView);
  const moments = useChangeGlow({
    network: networkKey,
    nodeReads,
    edgeReads,
    sizes: network?.sizes ?? [],
    edgesPerNode: network?.edgesPerNode ?? 0,
    state,
  });
  const onNodesInView = useCallback((runs: NodeRange[]) => setInView(runs), []);
  return {
    changeGlow: state,
    changeStatus: status,
    moments,
    onNodesInView,
    onNodeByte: (byte: number) => dispatch(toggleNodeByte(byte)),
    onEdgeByte: (byte: number) => dispatch(toggleEdgeByte(byte)),
    onNodeBytes: (bytes: number[]) => dispatch(setNodeBytes(bytes)),
    onEdgeBytes: (bytes: number[]) => dispatch(setEdgeBytes(bytes)),
    onTo: (on: boolean) => dispatch(setTo(on)),
  };
}
