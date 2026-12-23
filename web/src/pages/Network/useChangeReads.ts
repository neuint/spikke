import { MAX_BYTES_PER_REQUEST } from '@core';
import { type Network, type Piece, piecesOf, splitPieces } from '@domain/network';
import { edgeBytes, NODE_BYTES, Section } from '@domain/record';
import {
  type ChangeGlowState,
  MAX_WATCH_REQUESTS,
  READ_EVERY_MS,
  type Read,
  WATCH_ALL_NODES,
} from '@features/changeGlow';
import { type StitchedPiece, useGetPiecesQuery } from '@features/readBytes';
import type { NodeRange } from '@features/spaceView';
import { useMemo } from 'react';

/** Runs of nodes in view closer than this many records are read as one. */
const MERGE_GAP = 8;
const NO_READS: Read[] = [];

/** Whether a part's records can be read between its ticks: it runs, and not in the file tier. */
const readable = (piece: Piece) => piece.part?.running === true && piece.part.tier !== 'file';

/**
 * The pieces of a section to read for its changes: every record of a network of at most
 * `WATCH_ALL_NODES` nodes; of a larger one, the nodes in view (none while it is a cloud),
 * close runs joined, at most `MAX_WATCH_REQUESTS` of them, those nearest to the centre first.
 * Only parts that run are read, and a request never splits the edges of a node.
 */
export function changePieces(
  network: Network,
  section: Section,
  recordBytes: number,
  inView: NodeRange[] | null,
): Piece[] {
  const perNode = section === Section.Edges ? network.edgesPerNode : 1;
  const nodesEach = Math.max(1, Math.floor(MAX_BYTES_PER_REQUEST / recordBytes / perNode));
  const cut = (pieces: Piece[]) => splitPieces(pieces.filter(readable), nodesEach * perNode);
  if (network.nodeCount <= WATCH_ALL_NODES) {
    return cut(piecesOf(network, perNode, 0, network.nodeCount * perNode));
  }
  const pieces: Piece[] = [];
  for (const run of joined(inView ?? [])) {
    pieces.push(
      ...cut(piecesOf(network, perNode, run.first * perNode, (run.end - run.first) * perNode)),
    );
  }
  return pieces.slice(0, MAX_WATCH_REQUESTS);
}

/** The runs with those less than `MERGE_GAP` apart joined, in the order of their first run. */
function joined(runs: NodeRange[]): NodeRange[] {
  const order = runs.map((run, at) => ({ ...run, at })).sort((a, b) => a.first - b.first);
  const groups: (NodeRange & { at: number })[] = [];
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
    nodes: reads && state.nodeBytes.length > 0,
    edges: reads && (state.edgeBytes.length > 0 || state.to),
  };
}

/** Why nothing glows, or null when something may. */
function statusOf(network: Network | undefined, inView: NodeRange[] | null): string | null {
  const running = network?.parts.filter(part => part.running) ?? [];
  if (!network || running.length === 0) return 'Nothing glows: no part of this network runs.';
  if (running.every(part => part.tier === 'file')) {
    return 'Nothing glows: the parts that run are in the file tier, whose records are read only by the run.';
  }
  if (network.nodeCount > WATCH_ALL_NODES && (inView ?? []).length === 0) {
    return 'Too large to watch whole: zoom in until nodes are drawn one by one.';
  }
  return null;
}

/** One section's changes read every `READ_EVERY_MS`, as reads of its pieces. */
function useSectionReads(
  network: Network | undefined,
  section: Section,
  reads: boolean,
  inView: NodeRange[] | null,
): Read[] {
  const recordBytes =
    section === Section.Edges ? edgeBytes(network?.sizes.length ?? 0) : NODE_BYTES;
  const perNode = section === Section.Edges ? (network?.edgesPerNode ?? 1) : 1;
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
      first: (piece.part?.firstNode ?? 0) + piece.first / perNode,
      bytes: currentData[at],
    }));
  }, [currentData, pieces, section, perNode]);
}

/**
 * The reads of the node and edge sections that the change glow compares, and why nothing glows
 * when nothing can.
 */
export function useChangeReads(
  network: Network | undefined,
  showsSpace: boolean,
  state: ChangeGlowState,
  inView: NodeRange[] | null,
): { nodeReads: Read[]; edgeReads: Read[]; status: string | null } {
  const { nodes, edges } = sectionsToRead(network, showsSpace, state);
  const nodeReads = useSectionReads(network, Section.Nodes, nodes, inView);
  const edgeReads = useSectionReads(network, Section.Edges, edges, inView);
  return { nodeReads, edgeReads, status: statusOf(network, inView) };
}
