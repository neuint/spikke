import { monitorApi } from '@core/api';
import type { Traffic, TrafficHistory } from '@domain/traffic';

export type TrafficRequest = {
  /** The machine that holds the replica. */
  machine: string;
  replicaName: string;
};

export const trafficApi = monitorApi.injectEndpoints({
  endpoints: build => ({
    getTraffic: build.query<Traffic, TrafficRequest>({
      query: ({ machine, replicaName }) =>
        `replicas/${encodeURIComponent(replicaName)}/traffic?machine=${encodeURIComponent(machine)}`,
    }),
    getTrafficHistory: build.query<TrafficHistory, TrafficRequest>({
      query: ({ machine, replicaName }) =>
        `replicas/${encodeURIComponent(replicaName)}/traffic?history=minutes&machine=${encodeURIComponent(machine)}`,
    }),
  }),
});

export const { useGetTrafficQuery, useGetTrafficHistoryQuery } = trafficApi;
