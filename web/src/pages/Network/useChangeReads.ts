import { MAX_BYTES_PER_REQUEST } from '@core';
import { type Network, type Piece, piecesOf, splitPieces } from '@domain/network';
import { edgeBytes, NODE_BYTES, Section } from '@domain/record';
import {
  type ChangeGlowState,
  MAX_WATCH_REQUESTS,
  READ_EVERY_MS,
  type Read,
  WATCH_ALL_NEURONS,
} from '@features/changeGlow';
import { type StitchedPiece, useGetPiecesQuery } from '@features/readBytes';
import type { NeuronRange } from '@features/spaceView';
import { useMemo } from 'react';

/** Runs of neurons in view closer than this many records are read as one. */
const MERGE_GAP = 8;
const NO_READS: Read[] = [];

/** Whether a part's records can be read between its ticks: it runs, and not in the file tier. */
const readable = (piece: Piece) => piece.part?.running === true && piece.part.tier !== 'file';

/**
 * The pieces of a section to read for its changes: every record of a network of at most
 * `WATCH_ALL_NEURONS` neurons; of a larger one, the neurons in view (none while it is a cloud),
 * close runs joined, at most `MAX_WATCH_REQUESTS` of them, those nearest to the centre first.
 * Only parts that run are read, and a request never splits the synapses of a neuron.
 */
export function changePieces(
  network: Network,
  section: Section,
  recordBytes: number,
  inView: NeuronRange[] | null,
): Piece[] {
  const perNeuron = section === Section.Synapses ? network.edgesPerNode : 1;
  const neuronsEach = Math.max(1, Math.floor(MAX_BYTES_PER_REQUEST / recordBytes / perNeuron));
  const cut = (pieces: Piece[]) => splitPieces(pieces.filter(readable), neuronsEach * perNeuron);
  if (network.nodeCount <= WATCH_ALL_NEURONS) {
    return cut(piecesOf(network, perNeuron, 0, network.nodeCount * perNeuron));
  }
  const pieces: Piece[] = [];
  for (const run of joined(inView ?? [])) {
    pieces.push(
      ...cut(
        piecesOf(network, perNeuron, run.first * perNeuron, (run.end - run.first) * perNeuron),
      ),
    );
  }
  return pieces.slice(0, MAX_WATCH_REQUESTS);
}

/** The runs with those less than `MERGE_GAP` apart joined, in the order of their first run. */
function joined(runs: NeuronRange[]): NeuronRange[] {
  const order = runs.map((run, at) => ({ ...run, at })).sort((a, b) => a.first - b.first);
  const groups: (NeuronRange & { at: number })[] = [];
  for (const run of order) {
    const last = groups[groups.length - 1];
    if (last && run.first - last.end < MERGE_GAP) {
      last.end = Math.max(last.end, run.end);
      last.at = Math.min(last.at, run.at);
    } else groups.push({ ...run });
  }
  return groups.sort((a, b) => a.at - b.at).map(({ first, end }) => ({ first, end }));
}

/** Which sections are read: only with the space shown, a part running and a toggle on. */
export function sectionsToRead(
  network: Network | undefined,
  showsSpace: boolean,
  state: ChangeGlowState,
): { nodes: boolean; edges: boolean } {
  const reads = showsSpace && (network?.parts.some(part => part.running) ?? false);
  return {
    nodes: reads && state.neuronBytes.length > 0,
    edges: reads && (state.synapseBytes.length > 0 || state.to),
  };
}

/** Why nothing glows, or null when something may. */
function statusOf(network: Network | undefined, inView: NeuronRange[] | null): string | null {
  const running = network?.parts.filter(part => part.running) ?? [];
  if (!network || running.length === 0) return 'Nothing glows: no part of this network runs.';
  if (running.every(part => part.tier === 'file')) {
    return 'Nothing glows: the parts that run are in the file tier, whose records are read only by the run.';
  }
  if (network.nodeCount > WATCH_ALL_NEURONS && (inView ?? []).length === 0) {
    return 'Too large to watch whole: zoom in until neurons are drawn one by one.';
  }
  return null;
}

/** One section's changes read every `READ_EVERY_MS`, as reads of its pieces. */
function useSectionReads(
  network: Network | undefined,
  section: Section,
  reads: boolean,
  inView: NeuronRange[] | null,
): Read[] {
  const recordBytes =
    section === Section.Synapses ? edgeBytes(network?.sizes.length ?? 0) : NODE_BYTES;
  const perNeuron = section === Section.Synapses ? (network?.edgesPerNode ?? 1) : 1;
  // Polling returns a new network object for the same network: compare its parts by value.
  const partsKey =
    network?.parts
      .map(part => [
        part.machine,
        part.name,
        part.firstNode,
        part.nodeCount,
        part.running,
        part.tier,
      ])
      .join('|') ?? '';
  // biome-ignore lint/correctness/useExhaustiveDependencies: partsKey stands for network
  const pieces = useMemo(
    () => (network && reads ? changePieces(network, section, recordBytes, inView) : []),
    [partsKey, reads, section, recordBytes, inView],
  );
  const asked = useMemo(
    (): StitchedPiece[] =>
      pieces.map(piece => ({
        machine: piece.part?.machine ?? null,
        replicaName: piece.part?.name ?? '',
        first: piece.first,
        count: piece.count,
      })),
    [pieces],
  );
  const { currentData } = useGetPiecesQuery(
    { section, recordBytes, pieces: asked },
    { skip: asked.length === 0, pollingInterval: READ_EVERY_MS },
  );
  return useMemo(() => {
    if (!currentData || currentData.length !== pieces.length) return NO_READS;
    return pieces.map((piece, at) => ({
      key: `${section}/${piece.part?.machine}/${piece.part?.name}/${piece.first}/${piece.count}`,
      first: (piece.part?.firstNode ?? 0) + piece.first / perNeuron,
      bytes: currentData[at],
    }));
  }, [currentData, pieces, section, perNeuron]);
}

/**
 * The reads of the node and edge sections that the change glow compares, and why nothing glows
 * when nothing can.
 */
export function useChangeReads(
  network: Network | undefined,
  showsSpace: boolean,
  state: ChangeGlowState,
  inView: NeuronRange[] | null,
): { nodeReads: Read[]; edgeReads: Read[]; status: string | null } {
  const { nodes, edges } = sectionsToRead(network, showsSpace, state);
  const nodeReads = useSectionReads(network, Section.Neurons, nodes, inView);
  const edgeReads = useSectionReads(network, Section.Synapses, edges, inView);
  return { nodeReads, edgeReads, status: statusOf(network, inView) };
}
