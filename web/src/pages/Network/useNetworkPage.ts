import { useAppDispatch, useAppSelector } from '@core';
import { gapsOf, partHolding, piecesOf, shortNetworkId } from '@domain/network';
import {
  decodeSynapse,
  edgeBytes,
  OUTPUT_BYTES,
  readU32,
  Section,
  splitRecords,
} from '@domain/record';
import {
  formatPosition,
  indexOf,
  isInside,
  nodeCount,
  positionOf,
  projectionMatrix,
} from '@domain/space';
import { useSelectedReplica } from '@features/listReplicas';
import {
  type StitchedPiece,
  useGetBytesQuery,
  useGetStitchedBytesQuery,
} from '@features/readBytes';
import {
  MAX_NEURONS_DRAWN,
  type NeuronRange,
  resetView,
  selectNeuron,
  selectSpaceView,
  setAngleDegrees,
  setMode,
  setSliceCoordinate,
  sliceOf,
  strideFor,
  ViewMode,
} from '@features/spaceView';
import { useEffect, useMemo } from 'react';

const OUTPUTS_POLLING_INTERVAL = 1000;

export function useNetworkPage() {
  const dispatch = useAppDispatch();
  const view = useAppSelector(selectSpaceView);
  const { replica, network } = useSelectedReplica();
  // Compare by value: polling returns new objects for the same network.
  const sizesKey = network?.sizes.join('x') ?? '';
  // biome-ignore lint/correctness/useExhaustiveDependencies: sizesKey stands for network.sizes
  const sizes = useMemo(() => network?.sizes ?? [], [sizesKey]);
  const edgesPerNode = network?.edgesPerNode ?? 0;
  const neurons = nodeCount(sizes);
  const stride = strideFor(neurons, MAX_NEURONS_DRAWN);
  const networkKey = `${network?.id}/${sizesKey}/${network?.shardCount}`;
  const partsKey =
    network?.parts
      .map(part =>
        [part.machine, part.name, part.firstNode, part.nodeCount, part.running].join(':'),
      )
      .join('|') ?? '';

  // biome-ignore lint/correctness/useExhaustiveDependencies: another network resets the view
  useEffect(() => {
    dispatch(resetView());
  }, [dispatch, networkKey]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: partsKey stands for network.parts
  const missing = useMemo((): NeuronRange[] => (network ? gapsOf(network) : []), [partsKey]);

  // Outputs exist only while a replica runs, and are read only when every neuron is drawn:
  // each running part is asked for its own, and the answers are joined by neuron index.
  // biome-ignore lint/correctness/useExhaustiveDependencies: partsKey stands for network.parts
  const outputPieces = useMemo((): StitchedPiece[] => {
    if (!network || stride !== 1) return [];
    return piecesOf(network, 1, 0, neurons).map(piece => ({
      machine: piece.part?.running ? piece.part.machine : null,
      replicaName: piece.part?.name ?? '',
      first: piece.first,
      count: piece.count,
    }));
  }, [partsKey, neurons, stride]);
  const anyRunning = outputPieces.some(piece => piece.machine !== null);
  const { currentData: outputBytes = [] } = useGetStitchedBytesQuery(
    { section: Section.Outputs, recordBytes: OUTPUT_BYTES, pieces: outputPieces },
    { skip: !anyRunning, pollingInterval: OUTPUTS_POLLING_INTERVAL },
  );
  const outputs = useMemo(() => {
    const values: number[] = [];
    for (let at = 0; at + 4 <= outputBytes.length; at += 4) values.push(readU32(outputBytes, at));
    return values;
  }, [outputBytes]);

  // The synapses of the selected neuron are with the part that holds it, on whatever machine.
  const selected = view.selected;
  const holder = network && selected !== null ? partHolding(network, selected) : undefined;
  const { currentData: synapseBytes = [] } = useGetBytesQuery(
    {
      machine: holder?.machine ?? '',
      replicaName: holder?.name ?? '',
      section: Section.Synapses,
      first: ((selected ?? 0) - (holder?.firstNode ?? 0)) * edgesPerNode,
      count: edgesPerNode,
    },
    { skip: !holder },
  );
  const targets = useMemo(() => {
    if (selected === null) return [];
    return splitRecords(synapseBytes, edgeBytes(sizes.length))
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
  const drawn =
    stride === 1 ? 'all drawn' : `every ${stride.toLocaleString('en')}th drawn, so all of it shows`;
  let note = `${neurons.toLocaleString('en')} neurons, ${drawn}. Click one.`;
  if (selected !== null && !holder) {
    note = `Neuron ${describe(selected)} is in a shard no reachable machine holds.`;
  } else if (selected !== null && holder) {
    const where =
      network && network.shardCount > 1 ? `, in shard ${holder.shard} on ${holder.machine}` : '';
    note = `Neuron ${describe(selected)}${where}. Synapses to ${
      targets.map(describe).join(', ') || 'nothing inside the space'
    }.`;
  }

  const held = network ? [...new Set(network.parts.map(part => part.machine))].join(', ') : '';
  const shards = !network
    ? ''
    : network.shardCount === 1
      ? `whole, on ${held}`
      : `${network.parts.length} of ${network.shardCount} shards, on ${held}`;

  return {
    replica,
    network,
    title: network
      ? `network ${shortNetworkId(network.id)} · ${sizes.join(' × ')} space · ${shards}`
      : '',
    // A file that can't be read is part of no network.
    problem: replica?.error ?? null,
    incomplete:
      network && network.missing.length > 0
        ? `No reachable machine holds shard ${network.missing.join(', ')} of ${network.shardCount}: its neurons are drawn as hollow red marks. The Machine page says which machines don't answer.`
        : null,
    sizes,
    view,
    matrix,
    slice,
    missing,
    outputs,
    targets,
    note,
    onSelect: (index: number | null) => dispatch(selectNeuron(index)),
    onMode: (mode: ViewMode) => dispatch(setMode(mode)),
    onAngle: (degrees: number) => dispatch(setAngleDegrees(degrees)),
    onSlice: (hidden: 0 | 1, value: number) => dispatch(setSliceCoordinate({ hidden, value })),
  };
}
