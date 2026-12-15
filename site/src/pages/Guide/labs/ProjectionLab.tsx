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

/**
 * The matrix of 3 rows and a column for each dimension that brings a space into three: dimension
 * 3 turns into dimension 0, 4 into 1, 5 into 2, 6 into 0 again and so on, the first by `angle`
 * and each next one by 0.7 of the one before. As `projectionMatrix` of the monitor's page.
 */
function matrix(space: Space, angle: number): number[][] {
  const columns = Math.max(3, space.used);
  const rows: number[][] = [0, 1, 2].map(axis =>
    Array.from({ length: columns }, (_, d) => (d === axis ? 1 : 0)),
  );
  for (let d = 3; d < space.used; d++) {
    const hidden = d - 3;
    const turn = angle * 0.7 ** hidden;
    if (hidden < 3) rows[hidden % 3][hidden % 3] = Math.cos(turn);
    rows[hidden % 3][d] = -Math.sin(turn);
  }
  return rows;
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
  const distance = Math.max(14, 2 * extent);
  const colours = COLOURS.map(name => colour(name));
  const points: { x: number; y: number; depth: number; scale: number; tone: number }[] = [];
  for (let k = 0; k < total; k++) {
    const position = positionOf(space.sizes, k * stride);
    const p = [0, 0, 0];
    for (let d = 0; d < space.used; d++) {
      const centred = position[d] - (space.sizes[d] - 1) / 2;
      for (let row = 0; row < 3; row++) p[row] += m[row][d] * centred;
    }
    const x = p[0] * Math.cos(yaw) + p[2] * Math.sin(yaw);
    const z = -p[0] * Math.sin(yaw) + p[2] * Math.cos(yaw);
    const y = p[1] * Math.cos(TILT) - z * Math.sin(TILT);
    const depth = p[1] * Math.sin(TILT) + z * Math.cos(TILT);
    // The camera stands twice the extent away, and no point comes nearer than a quarter of that.
    const scale = distance / Math.max(distance / 4, distance + depth);
    points.push({
      x: W / 2 + x * zoom * scale,
      y: H / 2 - y * zoom * scale,
      depth,
      scale,
      tone: position[3] ?? 0,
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

/** A space of four dimensions or more drawn in three, as the monitor's network page does it. */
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
  const names = Array.from({ length: Math.max(3, space.used) }, (_, d) => `d${d}`.padStart(5)).join(
    '  ',
  );
  return (
    <Lab title="Try it: turn the hidden dimensions into view">
      <Controls>
        <Field label="SPACE" value={text} onChange={change} />
        <Slider
          size="small"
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
          <Out error={error}>{`P =\n${rows.join('\n')}\n\n    ${names}`}</Out>
          <Soft>
            At angle 0 the columns past the third are zero: the copies along dimensions 3 and up lie
            on top of each other. Turning the angle up slides them apart, each dimension by a little
            less than the one before. Colour is the coordinate in dimension 3. Try{' '}
            <code>3x3x3x2x2x2x2</code>: seven dimensions.
          </Soft>
        </div>
      </div>
    </Lab>
  );
}
