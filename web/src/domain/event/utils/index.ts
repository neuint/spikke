import type { EventLog, EventPage } from '../types';

/** How many events the page keeps, as a run does (`KEPT_EVENTS` in `rust/src/domain/events.rs`). */
export const KEPT_EVENTS = 500;

export const EMPTY_LOG: EventLog = { events: [], next: 0 };

/**
 * The log with what an answer added. An answer that counts fewer events than the log has seen
 * comes from another run of the file: the log starts again, and the next request asks from 0.
 */
export function appendEvents(log: EventLog, page: EventPage): EventLog {
  if (page.next < log.next) return EMPTY_LOG;
  const added = page.events.filter(event => event.number >= log.next);
  if (added.length === 0 && page.next === log.next) return log;
  return { events: [...log.events, ...added].slice(-KEPT_EVENTS), next: page.next };
}

/** 14:03:07, in the browser's time zone. */
export function formatEventTime(atMs: number): string {
  const at = new Date(atMs);
  const two = (value: number) => value.toString().padStart(2, '0');
  return `${two(at.getHours())}:${two(at.getMinutes())}:${two(at.getSeconds())}`;
}
