import { monitorApi } from '@core/api';
import type { Machine } from '@domain/network';

export const machinesApi = monitorApi.injectEndpoints({
  endpoints: build => ({
    getMachines: build.query<Machine[], void>({ query: () => 'machines' }),
  }),
});

export const { useGetMachinesQuery } = machinesApi;
