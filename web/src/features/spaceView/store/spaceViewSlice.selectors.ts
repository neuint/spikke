import type { SpaceViewState } from './spaceViewSlice.types';

type WithSpaceView = { spaceView: SpaceViewState };

export const selectSpaceView = (state: WithSpaceView) => state.spaceView;
