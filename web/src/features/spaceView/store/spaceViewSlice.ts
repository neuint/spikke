import { createSlice, type PayloadAction } from '@reduxjs/toolkit';
import { ViewMode } from '../enums';
import type { SpaceViewState } from './spaceViewSlice.types';

const initialState: SpaceViewState = {
  mode: ViewMode.Turn,
  angleDegrees: 30,
  slice: [0, 0],
  selected: null,
};

export const spaceViewSlice = createSlice({
  name: 'spaceView',
  initialState,
  reducers: {
    setMode: (state, action: PayloadAction<ViewMode>) => {
      state.mode = action.payload;
    },
    setAngleDegrees: (state, action: PayloadAction<number>) => {
      state.angleDegrees = Math.min(90, Math.max(0, action.payload));
    },
    setSliceCoordinate: (state, action: PayloadAction<{ hidden: 0 | 1; value: number }>) => {
      state.slice[action.payload.hidden] = Math.max(0, Math.floor(action.payload.value));
    },
    selectNeuron: (state, action: PayloadAction<number | null>) => {
      state.selected = action.payload;
    },
    /** A different replica has a different space: nothing of the old view applies. */
    resetView: () => initialState,
  },
});

export const { setMode, setAngleDegrees, setSliceCoordinate, selectNeuron, resetView } =
  spaceViewSlice.actions;
