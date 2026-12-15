import {
  type Connect,
  type DestinationChange,
  finalDestinations,
  NO_INDEX,
  SynapseTargets,
} from '../../../model/targets';

// The steps of the synapseTarget lab: the walkthrough of rust/src/domain/synapse_target/ (a space of 5
// neurons in one dimension, entries of 14 bytes), then three barriers. Each barrier is cut into
// its removes and its appends (and its compaction), as `apply_barrier` does them, so every step
// shows one kind of write.

export const SIZES = [5];
export const NODES = 5;

export interface Step {
  label: string;
  /** What the step did, in a sentence. */
  note: string;
  targets: SynapseTargets;
  /** The bytes of the entries the step wrote, and of the links it changed. */
  hot: number[];
}

const APPENDS: [source: number, to: number, index: number][] = [
  [3, 0, 0],
  [1, 2, 0],
  [4, 0, 1],
  [2, 0, 0],
  [0, 4, 1],
  [3, 2, 1],
];

const name = (source: number, index: number) =>
  `${source} #${index === NO_INDEX ? 'NO_INDEX' : index}`;

/** The steps of a barrier of tick `tick`: its removes, its appends, and its compaction if the
 * holes then outweigh the entries. They end where `applyBarrier` ends. */
function barrier(
  tick: number,
  start: SynapseTargets,
  changes: DestinationChange[],
  connects: Connect[],
  why: string,
): Step[] {
  const steps: Step[] = [];
  const removing = start.clone();
  const removed: number[] = [];
  const joins: [number, number, number][] = [];
  const left: string[] = [];
  for (const { source, index, destination } of finalDestinations(changes)) {
    const now = removing.located(source, index);
    if (now !== undefined && now !== destination) {
      const linked = removing.remove(now, source, index);
      if (linked) removed.push(linked.entry, linked.link);
      left.push(`${name(source, index)} leaves neuron ${now}`);
    }
    if (now !== destination) joins.push([source, index, destination]);
  }
  for (const connect of connects) joins.push([connect.source, NO_INDEX, connect.to]);
  steps.push({
    label: `tick ${tick}: remove`,
    note: `Tick ${tick}'s barrier. ${why} First every synapse whose destination changed leaves the list that holds it: ${left.join(', ')}. Its bytes become zeros, a hole, and the free pointer stays.`,
    targets: removing,
    hot: removed,
  });
  const appending = removing.clone();
  joins.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const appended: number[] = [];
  for (const [source, index, record] of joins) {
    const linked = appending.append(record, source, index);
    appended.push(linked.entry, linked.link);
  }
  const outweigh = appending.holesBytes() > appending.liveBytes();
  steps.push({
    label: `tick ${tick}: append`,
    note: `Then every synapse joins the end of its new list, with the synapses to add, by source and then index: ${joins.map(([source, index, record]) => `${name(source, index)} → neuron ${record}`).join(', ')}. Holes ${appending.holesBytes()} bytes, entries ${appending.liveBytes()}: ${outweigh ? 'the holes outweigh the entries.' : 'no compaction.'}`,
    targets: appending,
    hot: appended,
  });
  if (outweigh) {
    const compacted = appending.clone();
    compacted.compact();
    steps.push({
      label: `tick ${tick}: compact`,
      note: `The holes took more bytes than the entries, so the heap is written again: every list in neuron order, its entries in list order, from byte 48. The section is ${compacted.used()} bytes again, and every head points at a new place.`,
      targets: compacted,
      hot: [],
    });
  }
  return steps;
}

/** Every step of the lab, from an empty section. */
export function targetsSteps(): Step[] {
  const empty = new SynapseTargets(SIZES, NODES);
  const steps: Step[] = [
    {
      label: 'empty',
      note: 'A section for 5 neurons with no lists: the free pointer is 48, the end of the heads, and every head is 0.',
      targets: empty,
      hot: [],
    },
  ];
  let targets = empty;
  for (const [source, to, index] of APPENDS) {
    targets = targets.clone();
    const linked = targets.append(to, source, index);
    const linkName =
      linked.link < 48 ? `the head of neuron ${to}` : `the link of the entry at ${linked.link - 6}`;
    steps.push({
      label: `${source}→${to} #${index}`,
      note: `Synapse ${index} of neuron ${source} leads to neuron ${to}: its entry goes at the free pointer, byte ${linked.entry}, and ${linkName} (byte ${linked.link}) now points at it. The free pointer moves on by 14.`,
      targets,
      hot: [linked.entry, linked.link],
    });
  }
  const at = (source: number, index: number) => targets.located(source, index) ?? 0;
  const ticks: [DestinationChange[], Connect[], string][] = [
    [[{ source: 4, index: 1, destination: 1 }], [], 'Synapse 1 of neuron 4 moves to neuron 1.'],
    [
      [{ source: 3, index: 0, destination: 3 }],
      [{ source: 1, to: 3 }],
      'Synapse 0 of neuron 3 moves to neuron 3, and neuron 1 adds a synapse to neuron 3 (connect).',
    ],
    [
      [],
      [],
      'Every synapse moves one neuron on, as in the drift model of the tests: 6 moves at once.',
    ],
  ];
  ticks.forEach(([changes, connects, why], k) => {
    const moves =
      k < 2
        ? changes
        : [
            [0, 1],
            [1, 0],
            [2, 0],
            [3, 0],
            [3, 1],
            [4, 1],
          ].map(([source, index]) => ({
            source,
            index,
            destination: (at(source, index) + 1) % NODES,
          }));
    const made = barrier(k + 1, targets, moves, connects, why);
    steps.push(...made);
    targets = made[made.length - 1].targets;
  });
  return steps;
}
