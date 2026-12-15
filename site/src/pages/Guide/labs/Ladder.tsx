import { useState } from 'react';
import { Code, prefersStill, useInterval } from '../../../components';

const RUNGS = [
  {
    to: 'cli',
    name: 'The command line',
    about: 'becomes a command with options.',
    code: 'spikke 64x64x16 3 g.bin',
  },
  {
    to: 'tick',
    name: 'The model and its ticks',
    about: 'Your neuron and synapse functions, and what one step of the network is.',
  },
  {
    to: 'plan',
    name: 'The plan',
    about: 'Where the data lives during the run (GPU, RAM or file) and how big a chunk is.',
  },
  {
    to: 'flow',
    name: 'The run',
    about: 'A loop over chunks: read, run a tick on the GPU, check, write. In a safe order.',
  },
  {
    to: 'file',
    name: 'The file',
    about:
      'A 360-byte header, then neuron records, synapse records, inboxes and the lists of synapses that lead to each neuron. Nothing else.',
  },
  {
    to: 'host',
    name: 'One GPU step',
    about: 'Upload a chunk, dispatch the shader, read it back, check the result.',
  },
  {
    to: 'dispatch',
    name: 'Invocations',
    about: 'Thousands of shader threads, each owning four neurons and their synapses.',
  },
  {
    to: 'words',
    name: 'Words and bytes',
    about: 'Records inside arrays of 32-bit words: shifts, masks and who may write what.',
  },
];

/** The levels of spikke, top to bottom; a light walks down them until the reader points at one. */
export function Ladder() {
  const [lit, setLit] = useState(0);
  const [paused, setPaused] = useState(false);
  useInterval(() => setLit(rung => (rung + 1) % RUNGS.length), 1100, !paused && !prefersStill());
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: pointing only stops the light; the links work without it.
    <div
      className="ladder"
      onMouseEnter={() => setPaused(true)}
      onMouseLeave={() => setPaused(false)}>
      {RUNGS.map((rung, index) => (
        <a
          key={rung.to}
          href={`#${rung.to}`}
          className={index === lit && !paused ? 'lit' : undefined}>
          <i>{index + 1}</i>
          <b>{rung.name}</b>
          <span>
            {rung.code && <Code>{rung.code}</Code>} {rung.about}
          </span>
        </a>
      ))}
    </div>
  );
}
