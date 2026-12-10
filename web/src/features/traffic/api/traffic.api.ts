import { monitorApi } from '@core/api';
import type { Traffic } from '@domain/traffic';

export const trafficApi = monitorApi.injectEndpoints({
  endpoints: build => ({
    getTraffic: build.query<Traffic, string>({
      query: name => `replicas/${encodeURIComponent(name)}/traffic`,
    }),
  }),
});

export const { useGetTrafficQuery } = trafficApi;
