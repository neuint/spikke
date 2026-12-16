import { monitorApi } from '@core/api';
import type { BytesRequest, StitchedRequest } from '../types';

// The monitor answers with raw bytes; they are kept as plain numbers so the store stays
// serialisable. Ranges are capped by MAX_BYTES_PER_REQUEST. An error is JSON, as elsewhere.
function bytesQuery({ machine, replicaName, section, first, count }: BytesRequest) {
  const name = encodeURIComponent(replicaName);
  const where = encodeURIComponent(machine);
  return {
    url: `replicas/${name}/bytes?machine=${where}&section=${section}&first=${first}&count=${count}`,
    responseHandler: async (response: Response) =>
      response.ok ? Array.from(new Uint8Array(await response.arrayBuffer())) : response.json(),
  };
}

export const bytesApi = monitorApi.injectEndpoints({
  endpoints: build => ({
    getBytes: build.query<number[], BytesRequest>({ query: bytesQuery }),
    // One range of a whole network: each piece is asked of the part that holds it, all at
    // once, and the answers are joined in order. What nobody holds, or what a part doesn't
    // answer, is zeros, so every record keeps its place.
    getStitchedBytes: build.query<number[], StitchedRequest>({
      async queryFn({ section, recordBytes, pieces }, _api, _options, baseQuery) {
        const answers = await Promise.all(
          pieces.map(async piece => {
            if (piece.machine === null || piece.count === 0) return [];
            const { machine, replicaName, first, count } = piece;
            const result = await baseQuery(
              bytesQuery({ machine, replicaName, section, first, count }),
            );
            return result.error ? [] : (result.data as number[]);
          }),
        );
        const bytes: number[] = [];
        pieces.forEach((piece, at) => {
          const length = piece.count * recordBytes;
          for (let k = 0; k < length; k++) bytes.push(answers[at][k] ?? 0);
        });
        return { data: bytes };
      },
    }),
    // The pieces of a section one answer each, in order: the bytes of a piece, or null for a
    // gap, a piece whose part didn't answer, or an answer shorter than asked. Nothing is filled
    // in, so a part that failed is never taken for records of zeros.
    getPieces: build.query<(number[] | null)[], StitchedRequest>({
      async queryFn({ section, recordBytes, pieces }, _api, _options, baseQuery) {
        const answers = await Promise.all(
          pieces.map(async piece => {
            if (piece.machine === null || piece.count === 0) return null;
            const { machine, replicaName, first, count } = piece;
            const result = await baseQuery(
              bytesQuery({ machine, replicaName, section, first, count }),
            );
            const bytes = result.error ? null : (result.data as number[]);
            return bytes && bytes.length >= count * recordBytes ? bytes : null;
          }),
        );
        return { data: answers };
      },
    }),
  }),
});

export const { useGetBytesQuery, useGetPiecesQuery, useGetStitchedBytesQuery } = bytesApi;
