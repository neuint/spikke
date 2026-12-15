import type { WordViewState } from './wordViewSlice.types';

type WithWordView = { wordView: WordViewState };

export const selectWordView = (state: WithWordView) => state.wordView;
