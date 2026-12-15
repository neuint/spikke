import { createApi, fetchBaseQuery } from '@reduxjs/toolkit/query/react';
import { MONITOR_URL, USES_EXAMPLE_DATA } from '../constants';
import { mockBaseQuery } from './mockBaseQuery';

/** The token `spikke monitor` prints in its link; every request must carry it. */
function tokenFromLocation(): string {
  return new URLSearchParams(window.location.search).get('token') ?? '';
}

const monitorBaseQuery = fetchBaseQuery({
  baseUrl: `${MONITOR_URL}/api/`,
  prepareHeaders: headers => {
    headers.set('Authorization', `Bearer ${tokenFromLocation()}`);
    return headers;
  },
});

/**
 * The one API of the page. Features add their endpoints with `monitorApi.injectEndpoints`.
 * With `PUBLIC_MONITOR_URL=mock` it answers from generated example data.
 */
export const monitorApi = createApi({
  reducerPath: 'monitorApi',
  baseQuery: USES_EXAMPLE_DATA ? mockBaseQuery : monitorBaseQuery,
  tagTypes: ['Replica'],
  endpoints: () => ({}),
});
