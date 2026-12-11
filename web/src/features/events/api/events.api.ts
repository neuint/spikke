import { monitorApi } from '@core/api';
import type { EventPage } from '@domain/event';

export type EventsRequest = {
  /** The machine that holds the replica. */
  machine: string;
  replicaName: string;
  /** The number of the first event wanted: `next` of the answer before. */
  after: number;
  /** How many seconds the monitor may hold the answer back until there is an event to tell. */
  waitSeconds: number;
};

export const eventsApi = monitorApi.injectEndpoints({
  endpoints: build => ({
    getEvents: build.query<EventPage, EventsRequest>({
      query: ({ machine, replicaName, after, waitSeconds }) =>
        `replicas/${encodeURIComponent(replicaName)}/events?after=${after}&wait=${waitSeconds}&machine=${encodeURIComponent(machine)}`,
    }),
  }),
});

export const { useGetEventsQuery } = eventsApi;
