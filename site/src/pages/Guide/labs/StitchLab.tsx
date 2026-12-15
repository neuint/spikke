import { useState } from 'react';
import { Controls, colour, Lab, Out, useCanvas } from '../../../components';
import { Checkbox, Slider } from '../../../ds';
import { type Part, pieces } from '../../../model/stitch';

const TOTAL = 384;
const MACHINES = [
  { machine: 'fra', tone: 't1', colour: 'primary' },
  { machine: 'iad', tone: 't2', colour: 'highlight' },
  { machine: 'sgp', tone: 't3', colour: 'warning' },
];
const PARTS: Part[] = MACHINES.map(({ machine }, shard) => ({
  machine,
  shard,
  first: (TOTAL * shard) / 3,
  count: TOTAL / 3,
  name: `net.${shard}of3.bin`,
}));

/** One network held by three machines: what the page asks of whom, and what a missing one leaves. */
export function StitchLab() {
  const [answers, setAnswers] = useState([true, true, true]);
  const [first, setFirst] = useState(100);
  const [wanted, setWanted] = useState(200);
  const count = Math.min(wanted, TOTAL - first);
  const held = PARTS.filter(part => answers[part.shard]);

  const canvas = useCanvas((context, element) => {
    const W = element.width;
    const H = element.height;
    const columns = 64;
    const stepX = (W - 16) / columns;
    const stepY = (H - 16) / (TOTAL / columns);
    context.clearRect(0, 0, W, H);
    for (let neuron = 0; neuron < TOTAL; neuron++) {
      const part = held.find(p => neuron >= p.first && neuron < p.first + p.count);
      const inRange = neuron >= first && neuron < first + count;
      context.globalAlpha = inRange ? 1 : 0.35;
      context.beginPath();
      context.arc(
        8 + ((neuron % columns) + 0.5) * stepX,
        8 + (Math.floor(neuron / columns) + 0.5) * stepY,
        inRange ? 5 : 3.5,
        0,
        7,
      );
      if (part) {
        context.fillStyle = colour(MACHINES[part.shard].colour);
        context.fill();
      } else {
        context.strokeStyle = colour('danger');
        context.lineWidth = 1.2;
        context.stroke();
      }
    }
    context.globalAlpha = 1;
  });

  const lines = pieces(held, TOTAL, first, count).map(piece => {
    const part = piece.part;
    if (!part) return `gap      ${piece.count} records nobody holds: zeros keep their place`;
    const from = part.first + piece.first;
    return `ask ${part.machine}  GET /api/replicas/${part.name}/bytes?machine=${part.machine}&section=neurons&first=${piece.first}&count=${piece.count}     (neurons ${from}–${from + piece.count - 1})`;
  });
  return (
    <Lab title="Try it: take machines away">
      <Controls>
        {PARTS.map(part => (
          <Checkbox
            key={part.machine}
            checked={answers[part.shard]}
            onChange={on =>
              setAnswers(old => old.map((was, shard) => (shard === part.shard ? on : was)))
            }>
            {part.machine} answers (shard {part.shard})
          </Checkbox>
        ))}
      </Controls>
      <div className="bar">
        {PARTS.map(part => (
          <div
            key={part.machine}
            className={answers[part.shard] ? MACHINES[part.shard].tone : 'gone'}
            style={{ flex: 1 }}>
            {answers[part.shard]
              ? `shard ${part.shard} on ${part.machine} · neurons ${part.first}–${part.first + part.count - 1}`
              : `shard ${part.shard}: nobody answers`}
          </div>
        ))}
      </div>
      <canvas ref={canvas} width={920} height={150} />
      <Controls>
        <Slider
          size="small"
          className="w-l"
          label="Read neurons from"
          min={0}
          max={TOTAL - 1}
          value={first}
          onChange={setFirst}
        />
        <Slider
          size="small"
          className="w-l"
          label="count"
          min={1}
          max={TOTAL}
          value={count}
          onChange={setWanted}
        />
      </Controls>
      <Out>
        {`neurons ${first}–${first + count - 1} of the network become ${lines.length} piece${lines.length === 1 ? '' : 's'}:\n${lines.join('\n')}`}
      </Out>
    </Lab>
  );
}
