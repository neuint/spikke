import { EventKind } from '@domain/event';

export const EVENTS_POLLING_INTERVAL = 2000;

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
