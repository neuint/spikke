import { type RefObject, useCallback, useEffect, useRef, useState } from 'react';
import { prefersStill } from '../../../components';

// The frame loop of the coverage page's pictures. A picture is a list of phases (the set-up, the
// ticks, what is checked), each of a few seconds, and is drawn from a `Frame`: the phase and how
// far into it the animation is. Ninety-odd pictures share one requestAnimationFrame loop and one
// IntersectionObserver, and only those on screen and playing are in the loop: a picture off
// screen costs nothing. Under prefers-reduced-motion a picture starts paused on its last frame,
// and its step controls still work.

/** One step of a picture: a short name for its button, and what it shows, in a sentence. */
export interface Phase {
  label: string;
  note: string;
  seconds: number;
}

/** Where an animation is: the phase, and the share of it (0 to 1) that has played. */
export interface Frame {
  phase: number;
  share: number;
}

/** How long the last frame stays before the animation starts again. */
export const HOLD_SECONDS = 2;

export function totalSeconds(phases: Phase[]): number {
  return phases.reduce((sum, phase) => sum + phase.seconds, 0);
}

/** The end of every phase, in seconds from the start. */
export function phaseEnds(phases: Phase[]): number[] {
  const ends: number[] = [];
  let at = 0;
  for (const phase of phases) {
    at += phase.seconds;
    ends.push(at);
  }
  return ends;
}

/** The frame at `time` seconds: a phase holds its end, so time 0 is the start of the first. */
export function frameAt(phases: Phase[], time: number): Frame {
  let start = 0;
  for (let phase = 0; phase < phases.length; phase++) {
    const end = start + phases[phase].seconds;
    if (time <= end || phase === phases.length - 1) {
      const share = phases[phase].seconds === 0 ? 1 : (time - start) / phases[phase].seconds;
      return { phase, share: Math.min(1, Math.max(0, share)) };
    }
    start = end;
  }
  return { phase: 0, share: 0 };
}

const NEAR = 1e-6;

/** The end of the phase after the one `time` is in (or in which it ends); after the last, the first. */
export function nextStop(phases: Phase[], time: number): number {
  const ends = phaseEnds(phases);
  return ends.find(end => end > time + NEAR) ?? ends[0];
}

/** The end of the phase before `time`, or the start of the animation. */
export function previousStop(phases: Phase[], time: number): number {
  const ends = phaseEnds(phases);
  let found = 0;
  for (const end of ends) if (end < time - NEAR) found = end;
  return found;
}

// One loop for every picture on screen.
const runners = new Set<(seconds: number) => void>();
let request: number | null = null;
let last: number | null = null;

function loop(now: number) {
  // 0.1 s at most, so a tab that was in the background doesn't jump ahead.
  const seconds = last === null ? 0 : Math.min(0.1, (now - last) / 1000);
  last = now;
  for (const runner of runners) runner(seconds);
  request = runners.size > 0 ? requestAnimationFrame(loop) : null;
  if (request === null) last = null;
}

function run(runner: (seconds: number) => void): () => void {
  runners.add(runner);
  if (request === null) request = requestAnimationFrame(loop);
  return () => {
    runners.delete(runner);
  };
}

// One observer for every picture.
const watched = new Map<Element, (visible: boolean) => void>();
let observer: IntersectionObserver | null = null;

function watch(element: Element, onChange: (visible: boolean) => void): () => void {
  if (typeof IntersectionObserver !== 'function') {
    onChange(true);
    return () => {};
  }
  observer ??= new IntersectionObserver(
    entries => {
      for (const entry of entries) watched.get(entry.target)?.(entry.isIntersecting);
    },
    { rootMargin: '80px 0px' },
  );
  watched.set(element, onChange);
  observer.observe(element);
  return () => {
    watched.delete(element);
    observer?.unobserve(element);
  };
}

export interface Player {
  /** The element whose being on screen lets the animation run. */
  ref: RefObject<HTMLDivElement | null>;
  frame: Frame;
  playing: boolean;
  toggle: () => void;
  /** To the end of the next phase, paused. */
  step: () => void;
  /** To the end of the phase before, paused. */
  back: () => void;
  /** To the end of phase `phase`, paused. */
  jump: (phase: number) => void;
}

/** Plays `phases` over and over while the element of `ref` is on screen. */
export function usePlayer(phases: Phase[]): Player {
  const ref = useRef<HTMLDivElement>(null);
  const total = totalSeconds(phases);
  const [still] = useState(prefersStill);
  const [time, setTime] = useState(() => (still ? total : 0));
  const [playing, setPlaying] = useState(!still);
  const [visible, setVisible] = useState(false);

  useEffect(() => {
    const element = ref.current;
    return element ? watch(element, setVisible) : undefined;
  }, []);
  useEffect(() => {
    if (!playing || !visible) return;
    return run(seconds =>
      setTime(now => (now + seconds > total + HOLD_SECONDS ? 0 : now + seconds)),
    );
  }, [playing, visible, total]);

  const pauseAt = useCallback((at: number) => {
    setPlaying(false);
    setTime(at);
  }, []);
  return {
    ref,
    frame: frameAt(phases, Math.min(time, total)),
    playing,
    toggle: () => setPlaying(on => !on),
    step: () => pauseAt(nextStop(phases, Math.min(time, total))),
    back: () => pauseAt(previousStop(phases, Math.min(time, total))),
    jump: phase => pauseAt(phaseEnds(phases)[phase] ?? total),
  };
}
