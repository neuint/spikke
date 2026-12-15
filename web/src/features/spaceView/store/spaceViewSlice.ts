import { createSlice, type PayloadAction } from '@reduxjs/toolkit';
import { ViewMode } from '../enums';
import type { SpaceViewState } from './spaceViewSlice.types';

const initialState: SpaceViewState = {
  mode: ViewMode.Turn,
  angleDegrees: 30,
  slice: [],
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
    setSliceCoordinate: (state, action: PayloadAction<{ hidden: number; value: number }>) => {
      const { hidden, value } = action.payload;
      while (state.slice.length <= hidden) state.slice.push(0);
      state.slice[hidden] = Math.max(0, Math.floor(value));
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
