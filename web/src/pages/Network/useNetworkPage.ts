import { useAppDispatch, useAppSelector } from '@core';
import { decodeSynapse, EDGE_BYTES, readU32, Section, splitRecords } from '@domain/record';
import {
  formatPosition,
  indexOf,
  isInside,
  nodeCount,
  positionOf,
  projectionMatrix,
} from '@domain/space';
import { useSelectedReplica } from '@features/listReplicas';
import { useGetBytesQuery } from '@features/readBytes';
import {
  MAX_NEURONS_DRAWN,
  resetView,
  selectNeuron,
  selectSpaceView,
  setAngleDegrees,
  setMode,
  setSliceCoordinate,
  sliceOf,
  ViewMode,
} from '@features/spaceView';
import { useEffect, useMemo } from 'react';

const OUTPUTS_POLLING_INTERVAL = 1000;

export function useNetworkPage() {
  const dispatch = useAppDispatch();
  const view = useAppSelector(selectSpaceView);
  const { replica } = useSelectedReplica();
  const replicaName = replica?.name;
  // Compare the space by value: polling returns a new array for the same sizes.
  const sizesKey = replica?.sizes.join('x') ?? '';
  // biome-ignore lint/correctness/useExhaustiveDependencies: sizesKey stands for replica.sizes
  const sizes = useMemo(() => replica?.sizes ?? [], [sizesKey]);
  const edgesPerNode = replica?.edgesPerNode ?? 0;
  const drawn = Math.min(nodeCount(sizes), MAX_NEURONS_DRAWN);

  // biome-ignore lint/correctness/useExhaustiveDependencies: a new replica or space resets the view
  useEffect(() => {
    dispatch(resetView());
  }, [dispatch, replicaName, sizesKey]);

  const { data: outputBytes = [] } = useGetBytesQuery(
    { replicaName: replicaName ?? '', section: Section.Outputs, first: 0, count: drawn },
    { skip: !replicaName, pollingInterval: OUTPUTS_POLLING_INTERVAL },
  );
  const outputs = useMemo(() => {
    const values: number[] = [];
    for (let at = 0; at + 4 <= outputBytes.length; at += 4) values.push(readU32(outputBytes, at));
    return values;
  }, [outputBytes]);

  const selected = view.selected;
  const { data: synapseBytes = [] } = useGetBytesQuery(
    {
      replicaName: replicaName ?? '',
      section: Section.Synapses,
      first: (selected ?? 0) * edgesPerNode,
      count: edgesPerNode,
    },
    { skip: !replicaName || selected === null },
  );
  const targets = useMemo(() => {
    if (selected === null) return [];
    return splitRecords(synapseBytes, EDGE_BYTES)
      .map(record => decodeSynapse(record).to)
      .filter(to => isInside(sizes, to))
      .map(to => indexOf(sizes, to));
  }, [synapseBytes, selected, sizes]);

  const turned = view.mode === ViewMode.Turn ? (view.angleDegrees * Math.PI) / 180 : 0;
  const matrix = useMemo(() => projectionMatrix(sizes.length, turned), [sizes, turned]);
  const [sliceThird, sliceFourth] = view.slice;
  const slice = useMemo(
    () => sliceOf(sizes, view.mode, [sliceThird, sliceFourth]),
    [sizes, view.mode, sliceThird, sliceFourth],
  );

  const describe = (index: number) =>
    `${index} at ${formatPosition(sizes, positionOf(sizes, index))}`;
  const note =
    selected === null
      ? `${nodeCount(sizes).toLocaleString('en')} neurons, the first ${drawn.toLocaleString('en')} drawn. Click one.`
      : `Neuron ${describe(selected)}. Synapses to ${targets.map(describe).join(', ') || 'nothing inside the space'}.`;

  return {
    replica,
    sizes,
    view,
    matrix,
    slice,
    outputs,
    targets,
    note,
    onSelect: (index: number | null) => dispatch(selectNeuron(index)),
    onMode: (mode: ViewMode) => dispatch(setMode(mode)),
    onAngle: (degrees: number) => dispatch(setAngleDegrees(degrees)),
    onSlice: (hidden: 0 | 1, value: number) => dispatch(setSliceCoordinate({ hidden, value })),
  };
}
