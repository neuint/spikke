import type { EventKind } from '../enums';

/** Something that happened in a run, as the process that runs it tells it. */
export type RunEvent = {
  /** Counts the events of the run from 0: it only grows. */
  number: number;
  /** Milliseconds since the Unix epoch. */
  atMs: number;
  /** The tick count of the run when it happened. */
  tick: number;
  kind: EventKind;
  text: string;
};

/** One answer of the monitor: the events from the number that was asked for. */
export type EventPage = {
  events: RunEvent[];
  /** The number to ask with the next time. */
  next: number;
};

/** The events the page has collected from the answers so far. */
export type EventLog = {
  events: RunEvent[];
  next: number;
};
