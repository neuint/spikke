import { createStore } from '@core';
import { Section } from '@domain/record';
import { bytesApi } from '../bytes.api';

describe('getPieces', () => {
  it('answers of a part that failed are null', async () => {
    const store = createStore();
    const piece = (replicaName: string, first: number) => ({
      machine: 'fra',
      replicaName,
      first,
      count: 2,
    });
    const result = await store.dispatch(
      bytesApi.endpoints.getPieces.initiate({
        section: Section.Neurons,
        recordBytes: 17,
        pieces: [
          piece('0a', 0),
          piece('nobody', 0),
          piece('0a', 4),
          { machine: null, replicaName: '', first: 0, count: 3 },
        ],
      }),
    );
    const answers = result.data ?? [];
    expect(answers).toHaveLength(4);
    expect(answers[0]).toHaveLength(34);
    expect(answers[1]).toBeNull();
    expect(answers[2]).toHaveLength(34);
    expect(answers[3]).toBeNull();
  });
});
