import { monitorApi } from '@core/api';
import type { BytesRequest } from '../types';

export const bytesApi = monitorApi.injectEndpoints({
  endpoints: build => ({
    // The monitor answers with raw bytes; they are kept as plain numbers so the store stays
    // serialisable. Ranges are capped by MAX_BYTES_PER_REQUEST.
    getBytes: build.query<number[], BytesRequest>({
      query: ({ replicaName, section, first, count }) =>
        `replicas/${encodeURIComponent(replicaName)}/bytes?section=${section}&first=${first}&count=${count}`,
    }),
  }),
});

export const { useGetBytesQuery } = bytesApi;
