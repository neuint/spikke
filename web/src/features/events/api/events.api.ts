import { monitorApi } from '@core/api';
import type { EventPage } from '@domain/event';

export type EventsRequest = {
  /** The machine that holds the replica. */
  machine: string;
  replicaName: string;
  /** The number of the first event wanted: `next` of the answer before. */
  after: number;
};

export const eventsApi = monitorApi.injectEndpoints({
  endpoints: build => ({
    getEvents: build.query<EventPage, EventsRequest>({
      query: ({ machine, replicaName, after }) =>
        `replicas/${encodeURIComponent(replicaName)}/events?after=${after}&machine=${encodeURIComponent(machine)}`,
    }),
  }),
});

export const { useGetEventsQuery } = eventsApi;
