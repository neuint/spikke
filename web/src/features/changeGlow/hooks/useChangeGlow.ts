import { type ChangeMoments, changedNeurons, changedSynapses } from '@domain/change';
import type { Sizes } from '@domain/space';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { ChangeGlowState } from '../store';
import { NO_MOMENTS, noteRead, type Read } from '../utils/moments';

type ChangeGlowArgs = {
  /** Names what is read: another network, or another space, forgets everything read. */
  network: string;
  nodeReads: Read[];
  edgeReads: Read[];
  sizes: Sizes;
  edgesPerNode: number;
  state: ChangeGlowState;
};

/**
 * When each neuron and synapse last changed, from the reads of the node and edge sections, by
 * the bytes `state` selects: every new read is compared with the one before. Turning a byte on
 * or off doesn't read again; it counts from the next read on.
 */
export function useChangeGlow({
  network,
  nodeReads,
  edgeReads,
  sizes,
  edgesPerNode,
  state,
}: ChangeGlowArgs): ChangeMoments {
  // The moments are worked out in the effects, from the ref, never in a state updater: React
  // may call an updater twice, and `noteRead` keeps the reads it compared.
  const [moments, setMoments] = useState<ChangeMoments>(NO_MOMENTS);
  const momentsRef = useRef<ChangeMoments>(NO_MOMENTS);
  const note = useCallback((next: ChangeMoments) => {
    momentsRef.current = next;
    setMoments(next);
  }, []);
  const nodesBefore = useRef(new Map<string, Read>());
  const edgesBefore = useRef(new Map<string, Read>());
  const latest = useRef({ sizes, edgesPerNode, state });
  latest.current = { sizes, edgesPerNode, state };
  const space = `${network}/${sizes.join('x')}/${edgesPerNode}`;

  // biome-ignore lint/correctness/useExhaustiveDependencies: space names what is read
  useEffect(() => {
    nodesBefore.current = new Map();
    edgesBefore.current = new Map();
    momentsRef.current = NO_MOMENTS;
    setMoments(NO_MOMENTS);
  }, [space]);

  useEffect(() => {
    // No reads: the section isn't read (toggled off, the words shown, other pieces asked for).
    // What was read before it stopped is forgotten, or the first read after the pause would
    // show everything that changed meanwhile as changed just now.
    if (nodeReads.length === 0) {
      nodesBefore.current = new Map();
      return;
    }
    const { neuronBytes } = latest.current.state;
    note(
      noteRead(
        momentsRef.current,
        nodesBefore.current,
        nodeReads,
        (before, after) => ({
          neurons: changedNeurons(before.bytes ?? [], after.bytes ?? [], after.first, neuronBytes),
          synapses: [],
          moves: [],
        }),
        Date.now(),
      ),
    );
  }, [nodeReads, note]);

  useEffect(() => {
    if (edgeReads.length === 0) {
      edgesBefore.current = new Map();
      return;
    }
    const { sizes, edgesPerNode, state } = latest.current;
    note(
      noteRead(
        momentsRef.current,
        edgesBefore.current,
        edgeReads,
        (before, after) => ({
          neurons: [],
          ...changedSynapses(
            before.bytes ?? [],
            after.bytes ?? [],
            after.first,
            sizes,
            edgesPerNode,
            state.synapseBytes,
            state.to,
          ),
        }),
        Date.now(),
      ),
    );
  }, [edgeReads, note]);

  const watching = state.neuronBytes.length > 0 || state.synapseBytes.length > 0 || state.to;
  return watching ? moments : NO_MOMENTS;
}
