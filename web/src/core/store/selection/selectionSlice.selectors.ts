import type { SelectionState } from './selectionSlice.types';

export const selectReplicaName = (state: { selection: SelectionState }) =>
  state.selection.replicaName;
