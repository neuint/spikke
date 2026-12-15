import { useState } from 'react';
import { Choice, Controls, Lab, Out } from '../../../components';
import { Badge, Button } from '../../../ds';
import { headsBytes, NO_INDEX, type SynapseTargets } from '../../../model/targets';
import { NODES, targetsSteps } from './targetsSteps';

const STEPS = targetsSteps();

type Shown = 'section' | 'chunk 0' | 'chunk 1';

/** The cells of a section (or a view): the free pointer, the heads, and the heap, entry by entry
 * with the holes between them. `hot` names the bytes a step wrote. */
function Cells({ targets, hot }: { targets: SynapseTargets; hot: number[] }) {
  const heat = (from: number, to: number) => (hot.some(at => at >= from && at < to) ? ' hot' : '');
  const used = targets.used();
  const live = new Set<number>();
  for (let record = 0; record < targets.nodes; record++) {
    for (const at of targets.places(record)) live.add(at);
  }
  const cells = [
    <div key="free" className={`t0${heat(0, 8)}`}>
      <code>{used}</code>
      <small>0 · free pointer</small>
    </div>,
  ];
  for (let record = 0; record < targets.nodes; record++) {
    const at = targets.headOf(record);
    cells.push(
      <div key={`head${record}`} className={`t1${heat(at, at + 8)}`}>
        <code>{targets.read(at) || '0'}</code>
        <small>
          {at} · head of {targets.firstNode + record}
        </small>
      </div>,
    );
  }
  for (let at = headsBytes(targets.nodes); at < used; at += targets.entry) {
    if (!live.has(at)) {
      cells.push(
        <div key={at} className={`t0 hole${heat(at, at + targets.entry)}`}>
          <code>hole</code>
          <small>{at} · zeros</small>
        </div>,
      );
      continue;
    }
    const entry = targets.entryAt(at);
    const next = targets.read(at + targets.nextOffset);
    const connect = entry.index === NO_INDEX;
    cells.push(
      <div key={at} className={`${connect ? 't2' : 't3'}${heat(at, at + targets.entry)}`}>
        <code>
          {entry.source} #{connect ? 'NO_INDEX' : entry.index} → {next}
        </code>
        <small>{at} · source, index, next</small>
      </div>,
    );
  }
  return <div className="parts heap">{cells}</div>;
}

/** The synapseTarget section of five neurons, step by step: appends, a move, a connect, and a
 * barrier whose holes outweigh the entries, so it compacts; and the view of a chunk. */
export function TargetsLab() {
  const [at, setAt] = useState(6);
  const [shown, setShown] = useState<Shown>('section');
  const step = STEPS[at];
  const { targets } = step;
  // Chunks of 4 neurons, as a run makes them: the view of neurons 0–3, and of neuron 4.
  const view =
    shown === 'section'
      ? null
      : shown === 'chunk 0'
        ? targets.chunkView(0, 4)
        : targets.chunkView(4, 1);
  // The lists of what is shown, each byte (a head, an @place) counted in it: the section's, or
  // the view's, which are other bytes.
  const shownTargets = view ?? targets;
  const lines = Array.from({ length: shownTargets.nodes }, (_, record) => {
    const list = shownTargets
      .places(record)
      .map(place => {
        const entry = shownTargets.entryAt(place);
        return `${entry.source} #${entry.index === NO_INDEX ? 'NO_INDEX' : entry.index} @${place}`;
      })
      .join('  →  ');
    const head = String(shownTargets.read(shownTargets.headOf(record))).padStart(3);
    return `neuron ${shownTargets.firstNode + record}   head ${head}   ${list || '(empty)'}`;
  });
  const first = view ? view.firstNode : 0;
  const where = view
    ? `In the view of ${view.nodes === 1 ? `neuron ${first}` : `neurons ${first}–${first + view.nodes - 1}`}: heads and @ are bytes of the view, not of the section`
    : 'In the section: heads and @ are bytes of the section';
  return (
    <Lab title="Try it: the lists of five neurons">
      <Controls>
        <Button size="small" variant="bordered" onClick={() => setAt(0)}>
          Start
        </Button>
        <Button size="small" variant="bordered" onClick={() => setAt(Math.max(0, at - 1))}>
          Back
        </Button>
        <Button size="small" onClick={() => setAt(Math.min(STEPS.length - 1, at + 1))}>
          Step
        </Button>
        <Badge type="secondary">
          {at + 1} of {STEPS.length}: {step.label}
        </Badge>
        <Choice<Shown>
          label="Show"
          options={[
            { value: 'section', label: 'the section' },
            { value: 'chunk 0', label: 'the view of neurons 0–3' },
            { value: 'chunk 1', label: 'the view of neuron 4' },
          ]}
          value={shown}
          onChange={setShown}
        />
      </Controls>
      <Out>{step.note}</Out>
      {view ? <Cells targets={view} hot={[]} /> : <Cells targets={targets} hot={step.hot} />}
      <div className="legend">
        <Badge type="secondary">free pointer</Badge>
        <Badge type="primary">head: the first entry's byte, 0 for none</Badge>
        <Badge type="warning">entry: source, synapse index, next</Badge>
        <Badge type="highlight">a synapse added by connect: index NO_INDEX</Badge>
        <Badge type="secondary">hole: an entry removed, zeros</Badge>
      </div>
      <Out>
        {[
          where,
          '',
          ...lines,
          '',
          `section ${targets.used()} bytes: heads ${headsBytes(NODES)}, entries ${targets.liveBytes()}, holes ${targets.holesBytes()}`,
          view
            ? `the view: ${view.used()} bytes, its length in bytes 0..8, a head for each neuron of the chunk, its lists with no hole; a byte the model reads is one of the view`
            : '',
        ].join('\n')}
      </Out>
    </Lab>
  );
}
