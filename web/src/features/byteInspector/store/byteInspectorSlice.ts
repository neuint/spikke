import { Section } from '@domain/record/enums';
import { createSlice, type PayloadAction } from '@reduxjs/toolkit';
import type { ByteInspectorState } from './byteInspectorSlice.types';

export const MAX_RECORDS_SHOWN = 512;

const initialState: ByteInspectorState = {
  section: Section.Neurons,
  first: 0,
  count: 32,
  selected: 0,
};

export const byteInspectorSlice = createSlice({
  name: 'byteInspector',
  initialState,
  reducers: {
    setSection: (state, action: PayloadAction<Section>) => {
      state.section = action.payload;
      state.first = 0;
      state.selected = 0;
    },
    setRange: (state, action: PayloadAction<{ first: number; count: number }>) => {
      state.first = Math.max(0, Math.floor(action.payload.first) || 0);
      state.count = Math.min(MAX_RECORDS_SHOWN, Math.max(1, Math.floor(action.payload.count) || 1));
      state.selected = state.first;
    },
    selectRecord: (state, action: PayloadAction<number | null>) => {
      state.selected = action.payload;
    },
    /** Jump to one record of a section, for example from a synapse to its target neuron. */
    openRecord: (state, action: PayloadAction<{ section: Section; index: number }>) => {
      state.section = action.payload.section;
      state.first = Math.max(0, action.payload.index - (action.payload.index % state.count));
      state.selected = action.payload.index;
    },
  },
});

export const { setSection, setRange, selectRecord, openRecord } = byteInspectorSlice.actions;
