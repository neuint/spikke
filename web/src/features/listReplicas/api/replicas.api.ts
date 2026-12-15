import { monitorApi } from '@core/api';
import type { Replica } from '@domain/replica';

export const replicasApi = monitorApi.injectEndpoints({
  endpoints: build => ({
    getReplicas: build.query<Replica[], void>({
      query: () => 'replicas',
      providesTags: ['Replica'],
    }),
  }),
});

export const { useGetReplicasQuery } = replicasApi;
