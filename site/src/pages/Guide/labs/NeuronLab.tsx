import { useState } from 'react';
import { Controls, Field, Lab, Out } from '../../../components';
import { neuronRun } from '../../../model/neuron';
import { whole } from '../../../model/sizes';

const TICKS = 32;

/** What a run of ticks says about a neuron: when it fires, or where it comes to rest. */
function verdictOf(fired: number[], rest: number, threshold: number): string {
  if (fired.length === 0) {
    return `It never fires: at ${rest} what leaks away is what it gains, below the threshold of ${threshold}.`;
  }
  if (fired.length === 1) return `It fires once in ${TICKS} ticks, in tick ${fired[0]}.`;
  const period = fired[fired.length - 1] - fired[fired.length - 2];
  const every = period === 1 ? 'in every tick' : `every ${period} ticks`;
  return `It fires in ticks ${fired.join(', ')}: ${every}.`;
}

/** One neuron of the built-in model, tick by tick: what its drive and what it is sent make of it. */
export function NeuronLab() {
  const [driveText, setDriveText] = useState('12');
  const [receivedText, setReceivedText] = useState('5');
  const [startText, setStartText] = useState('0');
  const [thresholdText, setThresholdText] = useState('64');
  const drive = whole(driveText, 0, 23);
  const received = whole(receivedText, -100, 100, 0);
  const start = whole(startText, -100, 1000, 0);
  const threshold = whole(thresholdText, 1, 1000, 64);
  const run = neuronRun(start, threshold, drive, received, TICKS);
  const fired = run.flatMap((tick, at) => (tick.fired ? [at + 1] : []));
  return (
    <Lab title="Try it: one neuron, tick by tick">
      <Controls>
        <Field label="Drive (0 to 23)" width="s" value={driveText} onChange={setDriveText} />
        <Field
          label="Sent to it in every tick"
          width="s"
          value={receivedText}
          onChange={setReceivedText}
        />
        <Field label="Potential at the start" width="s" value={startText} onChange={setStartText} />
        <Field label="Threshold" width="s" value={thresholdText} onChange={setThresholdText} />
      </Controls>
      <div className="bytes">
        {run.map((tick, at) => (
          <span
            key={at}
            className={tick.fired ? 't3 hot' : 't1'}
            title={`after tick ${at + 1}${tick.fired ? ': fired' : ''}`}>
            {tick.fired ? '▲' : tick.potential}
          </span>
        ))}
      </div>
      <Out>
        {[
          `potential − potential / 4 + ${drive} + ${received}, ${TICKS} ticks; ▲ the neuron fired and starts again from 0`,
          verdictOf(fired, run[TICKS - 1].potential, threshold),
        ].join('\n')}
      </Out>
    </Lab>
  );
}
