import { selectionSlice, setReplicaName } from '../selectionSlice';
import { selectReplicaName } from '../selectionSlice.selectors';

describe('selectionSlice', () => {
  it('starts without a replica', () => {
    const state = selectionSlice.reducer(undefined, { type: 'init' });
    expect(selectReplicaName({ selection: state })).toBeNull();
  });

  it('remembers the chosen replica', () => {
    const state = selectionSlice.reducer(undefined, setReplicaName('0a'));
    expect(selectReplicaName({ selection: state })).toBe('0a');
  });
});
