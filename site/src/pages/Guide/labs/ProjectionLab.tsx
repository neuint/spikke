import { useEffect, useRef, useState } from 'react';
import {
  attempt,
  Controls,
  colour,
  Field,
  Lab,
  Out,
  prefersStill,
  Soft,
} from '../../../components';
import { Checkbox, Slider } from '../../../ds';
import { parseSpace, positionOf, type Space } from '../../../model/space';

const MAX_POINTS = 4096;
const TILT = 0.35;
const COLOURS = ['primary', 'warning', 'violet', 'highlight', 'danger'];

/** The 3 × 5 matrix that brings up to five dimensions into three: the hidden ones turn into view. */
function matrix(space: Space, angle: number): number[][] {
  const first = space.used > 3 ? angle : 0;
  const second = space.used > 4 ? angle * 0.7 : 0;
  return [
    [Math.cos(first), 0, 0, -Math.sin(first), 0],
    [0, Math.cos(second), 0, 0, -Math.sin(second)],
    [0, 0, 1, 0, 0],
  ];
}

function draw(canvas: HTMLCanvasElement, space: Space, angle: number, yaw: number) {
  const context = canvas.getContext('2d');
  if (!context) return;
  const W = canvas.width;
  const H = canvas.height;
  const m = matrix(space, angle);
  const total = Math.min(Number(space.total), MAX_POINTS);
  const stride = Math.max(1, Math.ceil(Number(space.total) / MAX_POINTS));
  const extent = Math.max(...space.sizes.slice(0, 3)) + (space.used > 3 ? 2 : 0);
  const zoom = (Math.min(W, H) * 0.8) / extent;
  const colours = COLOURS.map(name => colour(name));
  const points: { x: number; y: number; depth: number; scale: number; tone: number }[] = [];
  for (let k = 0; k < total; k++) {
    const position = positionOf(space.sizes, k * stride);
    const p = [0, 0, 0];
    for (let d = 0; d < 5; d++) {
      const centred = position[d] - (space.sizes[d] - 1) / 2;
      for (let row = 0; row < 3; row++) p[row] += m[row][d] * centred;
    }
    const x = p[0] * Math.cos(yaw) + p[2] * Math.sin(yaw);
    const z = -p[0] * Math.sin(yaw) + p[2] * Math.cos(yaw);
    const y = p[1] * Math.cos(TILT) - z * Math.sin(TILT);
    const depth = p[1] * Math.sin(TILT) + z * Math.cos(TILT);
    const scale = 14 / (14 + depth);
    points.push({
      x: W / 2 + x * zoom * scale,
      y: H / 2 - y * zoom * scale,
      depth,
      scale,
      tone: position[3],
    });
  }
  points.sort((a, b) => b.depth - a.depth);
  context.clearRect(0, 0, W, H);
  context.globalAlpha = 0.8;
  for (const point of points) {
    context.fillStyle = colours[point.tone % colours.length];
    context.beginPath();
    context.arc(point.x, point.y, 3.2 * point.scale, 0, 7);
    context.fill();
  }
  context.globalAlpha = 1;
}

/** A space of four or five dimensions drawn in three, as the monitor's network page does it. */
export function ProjectionLab() {
  const [text, setText] = useState('4x4x3x3x2');
  const [space, setSpace] = useState<Space>(() => parseSpace('4x4x3x3x2'));
  const [error, setError] = useState<string>();
  const [degrees, setDegrees] = useState(35);
  const [spin, setSpin] = useState(true);
  const canvas = useRef<HTMLCanvasElement>(null);
  const yaw = useRef(0.6);
  const angle = (degrees * Math.PI) / 180;

  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    draw(element, space, angle, yaw.current);
    if (!spin || prefersStill()) return;
    let visible = true;
    const observer = new IntersectionObserver(entries => {
      visible = entries[0].isIntersecting;
    });
    observer.observe(element);
    let frame = requestAnimationFrame(function turn() {
      if (visible) {
        yaw.current += 0.006;
        draw(element, space, angle, yaw.current);
      }
      frame = requestAnimationFrame(turn);
    });
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  }, [space, angle, spin]);

  const change = (value: string) => {
    setText(value);
    const parsed = attempt(() => parseSpace(value));
    setError(parsed.error);
    if (parsed.value) setSpace(parsed.value);
  };
  const rows = matrix(space, angle).map(
    row => `  [ ${row.map(v => v.toFixed(2).padStart(5)).join('  ')} ]`,
  );
  return (
    <Lab title="Try it: turn the hidden dimensions into view">
      <Controls>
        <Field label="SPACE" value={text} onChange={change} />
        <Slider
          className="w-l"
          label="Angle, degrees"
          min={0}
          max={90}
          value={degrees}
          onChange={setDegrees}
        />
        <Checkbox checked={spin} onChange={setSpin}>
          spin the camera
        </Checkbox>
      </Controls>
      <div className="split">
        <canvas ref={canvas} width={460} height={320} />
        <div>
          <Out
            error={error}>{`P =\n${rows.join('\n')}\n\n      d0     d1     d2     d3     d4`}</Out>
          <Soft>
            At angle 0 the last two columns are zero: the copies along dimensions 3 and 4 lie on top
            of each other. Turning the angle up slides them apart. Colour is the coordinate in
            dimension 3.
          </Soft>
        </div>
      </div>
    </Lab>
  );
}
