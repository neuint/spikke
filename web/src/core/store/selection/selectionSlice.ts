import { createSlice, type PayloadAction } from '@reduxjs/toolkit';
import type { SelectionState } from './selectionSlice.types';

const initialState: SelectionState = {
  replicaName: null,
};

export const selectionSlice = createSlice({
  name: 'selection',
  initialState,
  reducers: {
    setReplicaName: (state, action: PayloadAction<string | null>) => {
      state.replicaName = action.payload;
    },
  },
});

export const { setReplicaName } = selectionSlice.actions;
