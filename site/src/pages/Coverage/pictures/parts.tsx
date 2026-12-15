import type { ReactNode } from 'react';
import { num } from '../../../model/sizes';
import { parseSpace, type Space } from '../../../model/space';
import { ease, type Point } from '../../Guide/labs/svg';
import type { Frame, Phase } from './animate';

// What every picture of the coverage page is made of: its phases, a function from a frame to its
// SVG, and a few parts they all draw with. The drawings use the guide's SVG classes (site.css), in
// the design system's colours.

/** The width of every picture's viewBox; the height is the picture's own. */
export const WIDTH = 900;

export interface Drawn {
  phases: Phase[];
  height: number;
  /** What the picture shows, for a screen reader. */
  label: string;
  draw: (frame: Frame) => ReactNode;
}

/** The space of a detail's `space`, or of its first part that is one ("8 and 1x8"). */
export function spaceOf(text: string): Space | null {
  for (const part of text.split(/[\s(),]+/)) {
    try {
      return parseSpace(part);
    } catch {
      // Not a space: the next word may be.
    }
  }
  return null;
}

/** "7x11x13 · 1001 nodes", or the text as it is when it names no single space. */
export function spaceLabel(text: string): string {
  const space = spaceOf(text);
  if (!space || !/^\d+(x\d+)*$/.test(text.trim())) return text;
  return `${text} · ${num(space.total)} node${space.total === 1n ? '' : 's'}`;
}

export const plural = (count: number, word: string) =>
  `${num(count)} ${word}${count === 1 ? '' : 's'}`;

/** `share` of the way from `from` to `to`. */
export const mix = (from: number, to: number, share: number) => from + (to - from) * share;

/** 0 before `from`, 1 after `to`, eased between: the share of a part of a phase. */
export function span(share: number, from: number, to: number): number {
  if (share <= from) return 0;
  if (share >= to) return 1;
  return ease((share - from) / (to - from));
}

export const at = (points: [Point, Point], share: number): Point => [
  mix(points[0][0], points[1][0], share),
  mix(points[0][1], points[1][1], share),
];

/**
 * The tick a frame shows of a run of `ticks` ticks played in phase `phase`: 0 before it, counting
 * from 1 to `ticks` through it, `ticks` after it.
 */
export function tickOf(frame: Frame, phase: number, ticks: number): number {
  if (frame.phase < phase) return 0;
  if (frame.phase > phase) return ticks;
  return Math.min(ticks, Math.floor(frame.share * ticks) + 1);
}

/**
 * The share (0 to 1) of the cycle a phase is in, when it plays `cycles` cycles one after the
 * other: the last cycle ends at 1 instead of starting again at 0.
 */
export function cycleShare(share: number, cycles: number): number {
  const cycle = share * cycles;
  return cycle - Math.floor(Math.min(cycle, cycles - 1e-9));
}

/** `steps + 1` points along the quadratic Bézier curve from `from` through `control` to `to`. */
export function bezier(from: Point, control: Point, to: Point, steps = 16): Point[] {
  const points: Point[] = [];
  for (let k = 0; k <= steps; k++) {
    const t = k / steps;
    const a = (1 - t) * (1 - t);
    const b = 2 * (1 - t) * t;
    const c = t * t;
    points.push([
      a * from[0] + b * control[0] + c * to[0],
      a * from[1] + b * control[1] + c * to[1],
    ]);
  }
  return points;
}

/** The `d` of an SVG path of the quadratic Bézier curve from `from` through `control` to `to`. */
export const bezierPath = (from: Point, control: Point, to: Point) =>
  `M ${from[0]} ${from[1]} Q ${control[0]} ${control[1]} ${to[0]} ${to[1]}`;

/** A box with a title and a line under it, centred. */
export function Box({
  x,
  y,
  w,
  h,
  className = 'box',
  title,
  sub,
}: {
  x: number;
  y: number;
  w: number;
  h: number;
  className?: string;
  title?: string;
  sub?: string;
}) {
  const middle = y + h / 2 + (sub ? -2 : 4);
  return (
    <g>
      <rect className={className} x={x} y={y} width={w} height={h} rx={4} />
      {title && (
        <text className="t-title t-mid" x={x + w / 2} y={middle}>
          {title}
        </text>
      )}
      {sub && (
        <text className="t-soft t-mid" x={x + w / 2} y={middle + 15}>
          {sub}
        </text>
      )}
    </g>
  );
}

/** A small square in flight: a chunk, a signal batch, a vote. */
export function Packet({
  point,
  className = 'packet',
  size = 14,
  label,
}: {
  point: Point;
  className?: string;
  size?: number;
  label?: string;
}) {
  return (
    <g>
      <rect
        className={className}
        x={point[0] - size / 2}
        y={point[1] - size / 2}
        width={size}
        height={size}
        rx={2}
      />
      {label && (
        <text className="cv-small t-mid" x={point[0]} y={point[1] + 3.5}>
          {label}
        </text>
      )}
    </g>
  );
}

/** The line at the top of a picture: what it is of, with the test's numbers. */
export function Caption({ children }: { children: string }) {
  return (
    <text className="t-soft" x={14} y={20}>
      {children}
    </text>
  );
}

/** A check mark or a cross, and a word beside it. */
export function Mark({
  x,
  y,
  ok,
  children,
}: {
  x: number;
  y: number;
  ok: boolean;
  children: string;
}) {
  return (
    <text className={ok ? 'cv-ok' : 't-bad'} x={x} y={y}>
      {ok ? '✓ ' : '✗ '}
      {children}
    </text>
  );
}
