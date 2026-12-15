import { EventKind } from '@domain/event';

/**
 * The monitor holds a request for events back until one happens (`EVENTS_WAIT_SECONDS` at
 * most), so an event is on the page as it happens; this is the pause before the next request.
 */
export const EVENTS_POLLING_INTERVAL = 500;
/** At most `MAX_WAIT_SECONDS` of `rust/src/commands/monitor/`. */
export const EVENTS_WAIT_SECONDS = 5;

/** How many of the latest events the list shows. */
export const SHOWN_EVENTS = 50;

export const KIND_LABELS: Record<EventKind, string> = {
  [EventKind.Run]: 'run',
  [EventKind.Warning]: 'warning',
  [EventKind.Members]: 'replicas',
};

export const KIND_TONES: Record<EventKind, 'primary' | 'warning' | 'highlight'> = {
  [EventKind.Run]: 'primary',
  [EventKind.Warning]: 'warning',
  [EventKind.Members]: 'highlight',
};
