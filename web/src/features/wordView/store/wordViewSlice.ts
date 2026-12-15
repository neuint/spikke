import { Section } from '@domain/record';
import { createSlice, type PayloadAction } from '@reduxjs/toolkit';
import { Display } from '../enums';
import type { WordViewState } from './wordViewSlice.types';

const initialState: WordViewState = {
  display: Display.Space,
  section: Section.Neurons,
  anchor: { word: 0, serial: 0 },
};

export const wordViewSlice = createSlice({
  name: 'wordView',
  initialState,
  reducers: {
    setDisplay: (state, action: PayloadAction<Display>) => {
      state.display = action.payload;
    },
    setWordSection: (state, action: PayloadAction<Section>) => {
      state.section = action.payload;
    },
    /** Scrolls the list so that `word` is its first row. */
    showWord: (state, action: PayloadAction<number>) => {
      const word = Number.isFinite(action.payload) ? Math.max(0, Math.floor(action.payload)) : 0;
      state.anchor = { word, serial: state.anchor.serial + 1 };
    },
    /** Another network has other words: the list starts at its top again. */
    resetWords: state => {
      state.anchor = { word: 0, serial: state.anchor.serial + 1 };
    },
  },
});

export const { setDisplay, setWordSection, showWord, resetWords } = wordViewSlice.actions;
