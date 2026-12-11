import { type MouseEvent, useRef, useState } from 'react';
import {
  attempt,
  Controls,
  colour,
  Field,
  Lab,
  Out,
  Soft,
  useCanvas,
  useInterval,
} from '../../../components';
import { Button, Slider } from '../../../ds';
import { num } from '../../../model/sizes';
import { parseSpace, positionOf, type Space } from '../../../model/space';

type Geometry = { ox: number; oy: number; step: number; width: number; height: number };

/** A neuron's number and its position are the same thing: count and watch the wheels turn. */
export function SpaceLab() {
  const [text, setText] = useState('7x11x13');
  const [space, setSpace] = useState<Space>(() => parseSpace('7x11x13'));
  const [index, setIndex] = useState(1000);
  const [counting, setCounting] = useState(false);
  const [error, setError] = useState<string>();
  const previous = useRef<number[]>([]);
  const geometry = useRef<Geometry | null>(null);

  const last = Number(space.total) - 1;
  const go = (next: number) => setIndex(Math.max(0, Math.min(last, Math.round(next) || 0)));
  const changeSpace = (value: string) => {
    setText(value);
    const parsed = attempt(() => {
      const next = parseSpace(value);
      if (next.total > BigInt(Number.MAX_SAFE_INTEGER)) {
        throw new Error('too many neurons for this demo (the format itself allows it)');
      }
      return next;
    });
    setError(parsed.error);
    const next = parsed.value;
    if (next) {
      setSpace(next);
      setIndex(at => Math.min(at, Number(next.total) - 1));
    }
  };
  useInterval(() => setIndex(at => (at >= last ? 0 : at + 1)), 160, counting);

  const position = positionOf(space.sizes, index);
  const used = position.slice(0, space.used);
  let formula = String(used[used.length - 1]);
  for (let d = used.length - 2; d >= 0; d--)
    formula = `${used[d]} + ${space.sizes[d]}·(${formula})`;
  const moved = position.map(
    (coordinate, d) => previous.current[d] !== undefined && previous.current[d] !== coordinate,
  );
  previous.current = position;

  const [width, height] = [space.sizes[0], space.sizes[1] ?? 1];
  const canvas = useCanvas((context, element) => {
    const W = element.width;
    const H = element.height;
    const pad = 22;
    const step = Math.min((W - 2 * pad) / width, (H - 2 * pad) / height);
    const ox = (W - step * width) / 2;
    const oy = (H - step * height) / 2;
    geometry.current = { ox, oy, step, width, height };
    const cy = oy + (height - (position[1] ?? 0) - 0.5) * step;
    context.clearRect(0, 0, W, H);
    context.fillStyle = colour('line');
    if (width * height <= 6000) {
      for (let y = 0; y < height; y++) {
        for (let x = 0; x < width; x++) {
          context.beginPath();
          context.arc(
            ox + (x + 0.5) * step,
            oy + (height - y - 0.5) * step,
            Math.max(1, Math.min(4, step * 0.18)),
            0,
            7,
          );
          context.fill();
        }
      }
    } else {
      context.strokeStyle = colour('line');
      context.strokeRect(ox, oy, step * width, step * height);
    }
    // The path the counting takes: along dimension 0, then one step in dimension 1.
    context.strokeStyle = colour('primary', 0.35);
    context.lineWidth = Math.max(1.5, Math.min(5, step * 0.25));
    context.beginPath();
    context.moveTo(ox + 0.5 * step, cy);
    context.lineTo(ox + (position[0] + 0.5) * step, cy);
    context.stroke();
    context.fillStyle = colour('primary');
    context.beginPath();
    context.arc(ox + (position[0] + 0.5) * step, cy, Math.max(4, Math.min(9, step * 0.36)), 0, 7);
    context.fill();
    context.fillStyle = colour('ink-soft');
    context.font = '12px monospace';
    context.fillText('dimension 0 →', ox, H - 6);
    context.save();
    context.translate(12, oy + step * height);
    context.rotate(-Math.PI / 2);
    context.fillText('dimension 1 →', 0, 0);
    context.restore();
  });
  const pick = (event: MouseEvent<HTMLCanvasElement>) => {
    const g = geometry.current;
    if (!g) return;
    const box = event.currentTarget.getBoundingClientRect();
    const scale = event.currentTarget.width / box.width;
    const x = Math.floor(((event.clientX - box.left) * scale - g.ox) / g.step);
    const y = g.height - 1 - Math.floor(((event.clientY - box.top) * scale - g.oy) / g.step);
    if (x < 0 || y < 0 || x >= g.width || y >= g.height) return;
    const plane = g.width * g.height;
    go(Math.floor(index / plane) * plane + y * g.width + x);
  };

  const carries: number[] = [];
  let rest = index + 1;
  for (let d = 0; d < space.used && rest % space.sizes[d] === 0; d++) {
    carries.push(d);
    rest /= space.sizes[d];
  }
  const plane = width * height;
  return (
    <Lab title="Try it: the odometer">
      <Controls>
        <Field label="SPACE" value={text} onChange={changeSpace} />
        <Slider
          size="small"
          className="w-l"
          label={`Neuron index (0 to ${num(last)})`}
          min={0}
          max={last}
          value={index}
          onChange={go}
        />
        <Field
          label="Index"
          width="s"
          value={String(index)}
          onChange={value => go(Number(value))}
        />
        <Button size="small" variant="bordered" onClick={() => setCounting(on => !on)}>
          {counting ? '❚❚ Stop' : '▶ Count'}
        </Button>
      </Controls>
      <div className="odometer">
        {position.map((coordinate, d) => (
          <div key={d} className={d >= space.used ? 'off' : moved[d] ? 'tick' : undefined}>
            <b key={coordinate}>{coordinate}</b>
            <span>
              dim {d} · size {space.sizes[d]}
            </span>
          </div>
        ))}
      </div>
      <Out error={error}>
        neuron {num(index)} = {formula} → position ({used.join(', ')})
      </Out>
      <div className="split" style={{ marginTop: 10 }}>
        <div>
          <canvas ref={canvas} width={440} height={300} onClick={pick} />
          <Soft>
            The plane of dimensions 0 and 1 that the neuron is on. Click a point to go to it.
          </Soft>
        </div>
        <ul>
          <li>
            <b>Space:</b> {num(space.total)} neurons, numbered 0 to {num(last)}.
          </li>
          {space.used > 2 && (
            <li>
              <b>This plane:</b> dimensions 2 and up are at (
              {position.slice(2, space.used).join(', ')}). The plane holds {num(plane)} neurons; the
              next plane starts {num(plane)} later.
            </li>
          )}
          <li>
            <b>One step on:</b>{' '}
            {index >= last
              ? 'this is the last neuron.'
              : carries.length
                ? `dimension ${carries.join(' and ')} ${carries.length > 1 ? 'wrap' : 'wraps'} to 0 and ${carries.length > 1 ? 'carry' : 'carries'} into dimension ${carries[carries.length - 1] + 1}.`
                : 'only dimension 0 moves.'}
          </li>
          <li>
            <b>In a file:</b> its record starts at byte 360 + {num(index)} × 17 ={' '}
            {num(360 + index * 17)} (if the file holds the whole network).
          </li>
        </ul>
      </div>
    </Lab>
  );
}
