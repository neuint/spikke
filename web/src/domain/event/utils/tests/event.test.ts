import { EventKind } from '../../enums';
import type { RunEvent } from '../../types';
import { appendEvents, EMPTY_LOG, KEPT_EVENTS } from '../index';

const event = (number: number): RunEvent => ({
  number,
  atMs: 1000 * number,
  tick: number,
  kind: EventKind.Run,
  text: `event ${number}`,
});

describe('event log', () => {
  it('adds what an answer brings and remembers where to ask from', () => {
    const first = appendEvents(EMPTY_LOG, { events: [event(0), event(1)], next: 2 });
    expect(first.events.map(one => one.number)).toEqual([0, 1]);
    expect(first.next).toBe(2);
    // An answer to an older question repeats an event: it is taken once.
    const second = appendEvents(first, { events: [event(1), event(2)], next: 3 });
    expect(second.events.map(one => one.number)).toEqual([0, 1, 2]);
  });

  it('stays the same object when nothing happened', () => {
    const log = appendEvents(EMPTY_LOG, { events: [event(0)], next: 1 });
    expect(appendEvents(log, { events: [], next: 1 })).toBe(log);
  });

  it('starts again when the file is run again', () => {
    const log = appendEvents(EMPTY_LOG, { events: [event(0), event(1)], next: 2 });
    expect(appendEvents(log, { events: [], next: 1 })).toBe(EMPTY_LOG);
  });

  it('forgets the oldest events', () => {
    const many = Array.from({ length: KEPT_EVENTS + 5 }, (_, number) => event(number));
    const log = appendEvents(EMPTY_LOG, { events: many, next: many.length });
    expect(log.events).toHaveLength(KEPT_EVENTS);
    expect(log.events[0].number).toBe(5);
  });
});
