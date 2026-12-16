import { useAppDispatch, useAppSelector } from '@core';
import type { Network } from '@domain/network';
import {
  selectChangeGlow,
  setNeuronBytes,
  setSynapseBytes,
  setTo,
  toggleNeuronByte,
  toggleSynapseByte,
  useChangeGlow,
} from '@features/changeGlow';
import type { NeuronRange } from '@features/spaceView';
import { useCallback, useState } from 'react';
import { useChangeReads } from './useChangeReads';

/**
 * The change glow of the space: which bytes the user watches, the moments neurons and synapses
 * changed, read from the parts that run, and the neurons in view that the canvas reports.
 */
export function useChangeView(
  network: Network | undefined,
  networkKey: string,
  showsSpace: boolean,
) {
  const dispatch = useAppDispatch();
  const state = useAppSelector(selectChangeGlow);
  const [inView, setInView] = useState<NeuronRange[] | null>(null);
  const { nodeReads, edgeReads, status } = useChangeReads(network, showsSpace, state, inView);
  const moments = useChangeGlow({
    network: networkKey,
    nodeReads,
    edgeReads,
    sizes: network?.sizes ?? [],
    edgesPerNode: network?.edgesPerNode ?? 0,
    state,
  });
  const onNeuronsInView = useCallback((runs: NeuronRange[]) => setInView(runs), []);
  return {
    changeGlow: state,
    changeStatus: status,
    moments,
    onNeuronsInView,
    onNeuronByte: (byte: number) => dispatch(toggleNeuronByte(byte)),
    onSynapseByte: (byte: number) => dispatch(toggleSynapseByte(byte)),
    onNeuronBytes: (bytes: number[]) => dispatch(setNeuronBytes(bytes)),
    onSynapseBytes: (bytes: number[]) => dispatch(setSynapseBytes(bytes)),
    onTo: (on: boolean) => dispatch(setTo(on)),
  };
}
