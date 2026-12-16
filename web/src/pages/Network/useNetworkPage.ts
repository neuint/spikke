import { useAppDispatch, useAppSelector } from '@core';
import { gapsOf, partHolding, piecesOf, shortNetworkId } from '@domain/network';
import {
  decodeSynapse,
  edgeBytes,
  OUTPUT_BYTES,
  readU32,
  recordBytes,
  recordFields,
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
  ViewMode,
} from '@features/spaceView';
import {
  Display,
  describeWord,
  neuronOf,
  resetWords,
  selectWordView,
  setDisplay,
  setWordSection,
  showWord,
  useChangedBytes,
  WORD_BYTES,
  WORDS_POLLING_INTERVAL,
  type Word,
  wordAt,
  wordCount,
  wordRange,
} from '@features/wordView';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { useChangeView } from './useChangeView';

const OUTPUTS_POLLING_INTERVAL = 1000;
const NO_BYTES: number[] = [];

export function useNetworkPage() {
  const dispatch = useAppDispatch();
  const view = useAppSelector(selectSpaceView);
  const words = useAppSelector(selectWordView);
  const showsWords = words.display === Display.Words;
  const { replica, network } = useSelectedReplica();
  // Compare by value: polling returns new objects for the same network.
  const sizesKey = network?.sizes.join('x') ?? '';
  // biome-ignore lint/correctness/useExhaustiveDependencies: sizesKey stands for network.sizes
  const sizes = useMemo(() => network?.sizes ?? [], [sizesKey]);
  const edgesPerNode = network?.edgesPerNode ?? 0;
  const neurons = nodeCount(sizes);
  const drawsAll = neurons <= MAX_NEURONS_DRAWN;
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
    dispatch(resetWords());
  }, [dispatch, networkKey]);

  const change = useChangeView(network, networkKey, !showsWords);

  // biome-ignore lint/correctness/useExhaustiveDependencies: partsKey stands for network.parts
  const missing = useMemo((): NeuronRange[] => (network ? gapsOf(network) : []), [partsKey]);

  // Outputs exist only while a replica runs, and are read only when every neuron is drawn:
  // each running part is asked for its own, and the answers are joined by neuron index.
  // biome-ignore lint/correctness/useExhaustiveDependencies: partsKey stands for network.parts
  const outputPieces = useMemo((): StitchedPiece[] => {
    if (!network || !drawsAll || showsWords) return [];
    return piecesOf(network, 1, 0, neurons).map(piece => ({
      machine: piece.part?.running ? piece.part.machine : null,
      replicaName: piece.part?.name ?? '',
      first: piece.first,
      count: piece.count,
    }));
  }, [partsKey, neurons, drawsAll, showsWords]);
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
  const slice = useMemo(
    () => sliceOf(sizes, view.mode, view.slice),
    [sizes, view.mode, view.slice],
  );

  // The same network as the words the GPU holds it in: one section, as one array of `u32`.
  const section = words.section;
  const channels = replica?.channels ?? 1;
  const perNeuron = section === Section.Synapses ? edgesPerNode : 1;
  const size = recordBytes(section, channels, sizes.length);
  const totalRecords = neurons * perNeuron;
  const totalWords = wordCount(totalRecords, size);
  const wordsKey = `${networkKey}/${section}`;
  const firstWordOf = (neuron: number, of: Section) => {
    const each = of === Section.Synapses ? edgesPerNode : 1;
    return Math.floor((neuron * each * recordBytes(of, channels, sizes.length)) / WORD_BYTES);
  };
  const [firstInView, setFirstInView] = useState(0);
  const block = wordRange(firstInView, size, totalRecords).firstWord;
  const range = useMemo(() => wordRange(block, size, totalRecords), [block, size, totalRecords]);
  // Outputs exist only in a run; everything else is also read from a file nobody runs.
  // biome-ignore lint/correctness/useExhaustiveDependencies: partsKey stands for network.parts
  const wordPieces = useMemo((): StitchedPiece[] => {
    if (!network || !showsWords) return [];
    return piecesOf(network, perNeuron, range.firstRecord, range.records).map(piece => ({
      machine:
        piece.part && (section !== Section.Outputs || piece.part.running)
          ? piece.part.machine
          : null,
      replicaName: piece.part?.name ?? '',
      first: piece.first,
      count: piece.count,
    }));
  }, [partsKey, showsWords, perNeuron, range, section]);
  const runs = network?.parts.some(part => part.running) ?? false;
  const { currentData: wordBytes } = useGetStitchedBytesQuery(
    { section, recordBytes: size, pieces: wordPieces },
    {
      skip: wordPieces.length === 0,
      pollingInterval: runs ? WORDS_POLLING_INTERVAL : 0,
    },
  );
  // What was read last stays shown while the next range is on its way, so that scrolling from
  // one block of words into the next shows no gap.
  const [read, setRead] = useState<{ key: string; first: number; bytes: number[] } | null>(null);
  const firstByteRead = range.firstRecord * size;
  useEffect(() => {
    if (wordBytes) setRead({ key: wordsKey, first: firstByteRead, bytes: wordBytes });
  }, [wordBytes, wordsKey, firstByteRead]);
  const shown = read?.key === wordsKey ? read : null;
  const changed = useChangedBytes(wordsKey, shown?.first ?? 0, shown?.bytes ?? NO_BYTES);
  const fields = useMemo(
    () => recordFields(section, channels, sizes.length),
    [section, channels, sizes],
  );
  const wordAtIndex = useCallback(
    (index: number) =>
      shown ? wordAt(index, shown.bytes, shown.first, size, fields, changed) : undefined,
    [shown, size, fields, changed],
  );
  const neuronsOf = (word: Word) => [
    neuronOf(section, word.firstRecord, edgesPerNode),
    neuronOf(section, word.lastRecord, edgesPerNode),
  ];
  const still = runs
    ? 'Read again every second: a byte that changed is red for a moment.'
    : 'No replica runs this network, so nothing changes.';
  const wordNote = `${totalWords.toLocaleString('en')} words of 4 bytes: the ${section} of ${neurons.toLocaleString('en')} neurons, ${size} bytes a record, in the order the GPU holds them. A mark is where a record starts. ${
    section === Section.Outputs && !runs
      ? 'Outputs exist only while a replica runs: these are zeros.'
      : still
  }`;

  const describe = (index: number) =>
    `${index} at ${formatPosition(sizes, positionOf(sizes, index))}`;
  const drawn = drawsAll
    ? 'all drawn'
    : 'a cloud until you zoom in far enough to tell them apart, then each one in view';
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
    ...change,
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
    display: words.display,
    section,
    neurons,
    totalWords,
    anchor: words.anchor,
    wordAt: wordAtIndex,
    wordNote,
    describeWord: (word: Word) => describeWord(word, section, edgesPerNode),
    isWordSelected: (word: Word) => {
      const [from, to] = neuronsOf(word);
      return view.selected !== null && view.selected >= from && view.selected <= to;
    },
    onFirstWord: setFirstInView,
    onWord: (word: Word) => dispatch(selectNeuron(neuronsOf(word)[0])),
    // The words start at the neuron that is selected, in either direction of the switch.
    onDisplay: (display: Display) => {
      dispatch(setDisplay(display));
      if (display === Display.Words) dispatch(showWord(firstWordOf(view.selected ?? 0, section)));
    },
    onSection: (next: Section) => {
      dispatch(setWordSection(next));
      dispatch(showWord(firstWordOf(view.selected ?? 0, next)));
    },
    onNeuron: (neuron: number) => {
      dispatch(selectNeuron(neuron));
      dispatch(showWord(firstWordOf(neuron, section)));
    },
    onSelect: (index: number | null) => dispatch(selectNeuron(index)),
    onMode: (mode: ViewMode) => dispatch(setMode(mode)),
    onAngle: (degrees: number) => dispatch(setAngleDegrees(degrees)),
    onSlice: (hidden: number, value: number) => dispatch(setSliceCoordinate({ hidden, value })),
  };
}
