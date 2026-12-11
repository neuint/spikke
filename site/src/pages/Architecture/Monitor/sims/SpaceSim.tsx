import { type PointerEvent, useEffect, useRef, useState } from 'react';
import { Controls, colour, Lab, Out, prefersStill } from '../../../../components';
import { Checkbox, Select, Slider } from '../../../../ds';

const SPACES: Record<string, number[]> = {
  '2': [14, 10],
  '3': [8, 8, 6],
  '4': [6, 6, 5, 4],
  '5': [5, 5, 4, 3, 3],
};
const EDGES = 3;

type Mode = 'turn' | 'slice';
type View = {
  sizes: number[];
  mode: Mode;
  angle: number;
  auto: boolean;
  slice3: number;
  slice4: number;
};
type Dot = { x: number; y: number; z: number; depth: number; index: number; fire: boolean };

function positionOf(sizes: number[], index: number): number[] {
  const result = [0, 0, 0, 0, 0];
  let rest = index;
  for (let d = 0; d < sizes.length; d++) {
    result[d] = rest % sizes[d];
    rest = Math.floor(rest / sizes[d]);
  }
  return result;
}
/** A made-up target for a synapse: the same one every time for the same neuron and number. */
function targetOf(index: number, edge: number, count: number): number {
  let h = Math.imul(index * EDGES + edge + 1, 2654435761) >>> 0;
  h ^= h >>> 15;
  h = Math.imul(h, 2246822519) >>> 0;
  h ^= h >>> 13;
  return h % count;
}
const turned = (view: View) => view.sizes.length > 3 && view.mode === 'turn';
function matrix(view: View, angle: number): number[][] {
  const a = turned(view) ? angle : 0;
  const b = turned(view) && view.sizes.length === 5 ? angle * 0.7 : 0;
  return [
    [Math.cos(a), 0, 0, -Math.sin(a), 0],
    [0, Math.cos(b), 0, 0, -Math.sin(b)],
    [0, 0, 1, 0, 0],
  ];
}
function onSlice(view: View, p: number[]): boolean {
  if (view.sizes.length <= 3 || view.mode !== 'slice') return true;
  return p[3] === view.slice3 && (view.sizes.length < 5 || p[4] === view.slice4);
}

/** A prototype of the network screen: a small made-up network to orbit, slice and click. */
export function SpaceSim() {
  const [dimensions, setDimensions] = useState('5');
  const [mode, setMode] = useState<Mode>('turn');
  const [angle, setAngle] = useState(30);
  const [auto, setAuto] = useState(() => !prefersStill());
  const [slice3, setSlice3] = useState(0);
  const [slice4, setSlice4] = useState(0);
  const [selected, setSelected] = useState(-1);
  const [text, setText] = useState({ note: '', matrix: '' });

  const sizes = SPACES[dimensions];
  const high = sizes.length > 3;
  const view: View = { sizes, mode, angle, auto: auto && high && mode === 'turn', slice3, slice4 };
  // What the drawing loop reads: it runs outside React's renders.
  const live = useRef({ view, selected, yaw: 0.6, pitch: 0.35, time: 0, shown: [] as Dot[] });
  live.current.view = view;
  live.current.selected = selected;
  const canvas = useRef<HTMLCanvasElement>(null);
  const drag = useRef<{ x: number; y: number; moved: boolean } | null>(null);

  useEffect(() => {
    const element = canvas.current;
    const context = element?.getContext('2d');
    if (!element || !context) return;
    let last: number | null = null;
    let shownText = '';
    let request = requestAnimationFrame(function frame(now) {
      const state = live.current;
      if (last !== null) state.time += Math.min(0.1, (now - last) / 1000);
      last = now;
      const { sizes: size } = state.view;
      const count = size.reduce((a, b) => a * b, 1);
      const ratio = window.devicePixelRatio || 1;
      const w = element.clientWidth;
      const h = element.clientHeight;
      if (element.width !== Math.round(w * ratio)) {
        element.width = Math.round(w * ratio);
        element.height = Math.round(h * ratio);
      }
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      context.clearRect(0, 0, w, h);
      const degrees = state.view.auto ? 45 + 45 * Math.sin(state.time * 0.5) : state.view.angle;
      const P = matrix(state.view, (degrees * Math.PI) / 180);
      const extent = Math.max(...size.slice(0, 3)) + (turned(state.view) ? 2 : 0);
      const scale = (Math.min(w, h) * 0.8) / extent;
      const [cy, sy, cp, sp] = [
        Math.cos(state.yaw),
        Math.sin(state.yaw),
        Math.cos(state.pitch),
        Math.sin(state.pitch),
      ];
      const place = (p: number[]) => {
        const c = p.map((v, d) => (d < size.length ? v - (size[d] - 1) / 2 : 0));
        let [x, y, z] = [0, 0, 0];
        for (let d = 0; d < 5; d++) {
          x += P[0][d] * c[d];
          y += P[1][d] * c[d];
          z += P[2][d] * c[d];
        }
        const x1 = x * cy + z * sy;
        const z1 = -x * sy + z * cy;
        const y1 = y * cp - z1 * sp;
        const z2 = y * sp + z1 * cp;
        const depth = 14 / (14 + z2);
        return { x: w / 2 + x1 * scale * depth, y: h / 2 - y1 * scale * depth, z: z2, depth };
      };
      const shown: Dot[] = [];
      for (let index = 0; index < count; index++) {
        const p = positionOf(size, index);
        if (!onSlice(state.view, p)) continue;
        const phase = state.time * 2.2 - 0.8 * (p[0] + p[1] + p[2]) - 1.7 * p[3] - 2.3 * p[4];
        shown.push({ ...place(p), index, fire: Math.sin(phase) > 0.9 });
      }
      shown.sort((a, b) => b.z - a.z);
      state.shown = shown;
      const [quiet, firing, mark] = [colour('ink-soft'), colour('primary'), colour('warning')];
      for (const dot of shown) {
        context.globalAlpha = dot.fire ? 1 : 0.7;
        context.fillStyle = dot.fire ? firing : quiet;
        context.beginPath();
        context.arc(dot.x, dot.y, (dot.fire ? 4.2 : 2.4) * dot.depth, 0, 6.2832);
        context.fill();
      }
      context.globalAlpha = 1;
      const at = (index: number) => `(${positionOf(size, index).slice(0, size.length).join(', ')})`;
      let note = `Click a neuron. ${count} neurons, ${shown.length} drawn.`;
      if (state.selected >= 0 && state.selected < count) {
        const from = place(positionOf(size, state.selected));
        context.strokeStyle = mark;
        context.lineWidth = 1.6;
        const targets: string[] = [];
        for (let edge = 0; edge < EDGES; edge++) {
          const target = targetOf(state.selected, edge, count);
          const to = place(positionOf(size, target));
          targets.push(at(target));
          context.beginPath();
          context.moveTo(from.x, from.y);
          context.lineTo(to.x, to.y);
          context.stroke();
          context.beginPath();
          context.arc(to.x, to.y, 4, 0, 6.2832);
          context.stroke();
        }
        context.fillStyle = mark;
        context.beginPath();
        context.arc(from.x, from.y, 5.5, 0, 6.2832);
        context.fill();
        const off = onSlice(state.view, positionOf(size, state.selected))
          ? '.'
          : '. It is not on the current slice; targets off the slice are drawn where they would be.';
        note = `Neuron ${state.selected} at ${at(state.selected)}. Synapses to ${targets.join(', ')}${off}`;
      }
      const rows = P.map(row =>
        row
          .slice(0, Math.max(3, size.length))
          .map(v => v.toFixed(2).padStart(6))
          .join(''),
      );
      const matrixText = `P =\n${rows.join('\n')}`;
      // The text changes far less often than the picture: only then does React render again.
      if (note + matrixText !== shownText) {
        shownText = note + matrixText;
        setText({ note, matrix: matrixText });
      }
      request = requestAnimationFrame(frame);
    });
    return () => cancelAnimationFrame(request);
  }, []);

  const down = (event: PointerEvent<HTMLCanvasElement>) => {
    drag.current = { x: event.clientX, y: event.clientY, moved: false };
    event.currentTarget.setPointerCapture(event.pointerId);
  };
  const move = (event: PointerEvent<HTMLCanvasElement>) => {
    const from = drag.current;
    if (!from) return;
    const dx = event.clientX - from.x;
    const dy = event.clientY - from.y;
    const state = live.current;
    state.yaw += dx * 0.01;
    state.pitch = Math.max(-1.5, Math.min(1.5, state.pitch + dy * 0.01));
    drag.current = {
      x: event.clientX,
      y: event.clientY,
      moved: from.moved || Math.abs(dx) + Math.abs(dy) > 3,
    };
  };
  const up = (event: PointerEvent<HTMLCanvasElement>) => {
    const from = drag.current;
    drag.current = null;
    if (!from || from.moved) return;
    const box = event.currentTarget.getBoundingClientRect();
    const x = event.clientX - box.left;
    const y = event.clientY - box.top;
    let best = -1;
    let bestDistance = 14 * 14;
    for (const dot of live.current.shown) {
      const distance = (dot.x - x) ** 2 + (dot.y - y) ** 2;
      if (distance <= bestDistance) {
        bestDistance = distance;
        best = dot.index;
      }
    }
    setSelected(best);
  };
  const changeSpace = (value: string) => {
    setDimensions(value);
    setSelected(-1);
    setSlice3(0);
    setSlice4(0);
    const flat = SPACES[value].length === 2;
    live.current.yaw = flat ? 0 : 0.6;
    live.current.pitch = flat ? 0 : 0.35;
  };
  return (
    <Lab title="Try it: the network screen">
      <Controls>
        <Select
          className="w-l"
          size="small"
          label="Space"
          value={dimensions}
          onChange={changeSpace}
          options={[
            { value: '2', label: '2 dimensions · 14 × 10' },
            { value: '3', label: '3 · 8 × 8 × 6' },
            { value: '4', label: '4 · 6 × 6 × 5 × 4' },
            { value: '5', label: '5 · 5 × 5 × 4 × 3 × 3' },
          ]}
        />
        <Select
          className="w-m"
          size="small"
          label="View"
          value={mode}
          disabled={!high}
          onChange={value => setMode(value as Mode)}
          options={[
            { value: 'turn', label: 'project and turn' },
            { value: 'slice', label: 'slice' },
          ]}
        />
        {high && mode === 'turn' && (
          <>
            <Slider
              className="w-m"
              label="Turn, degrees"
              min={0}
              max={90}
              value={angle}
              disabled={auto}
              onChange={setAngle}
            />
            <Checkbox checked={auto} onChange={setAuto}>
              auto-turn
            </Checkbox>
          </>
        )}
        {high && mode === 'slice' && (
          <>
            <Slider
              className="w-s"
              label="d3 ="
              min={0}
              max={sizes[3] - 1}
              value={slice3}
              onChange={setSlice3}
            />
            {sizes.length === 5 && (
              <Slider
                className="w-s"
                label="d4 ="
                min={0}
                max={sizes[4] - 1}
                value={slice4}
                onChange={setSlice4}
              />
            )}
          </>
        )}
      </Controls>
      <canvas
        ref={canvas}
        className="space"
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={up}
      />
      <div className="split">
        <Out>{text.note}</Out>
        <Out>{text.matrix}</Out>
      </div>
    </Lab>
  );
}
