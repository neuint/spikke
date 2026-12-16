import type { ChangeGlowState } from './changeGlowSlice.types';

type WithChangeGlow = { changeGlow: ChangeGlowState };

export const selectChangeGlow = (state: WithChangeGlow) => state.changeGlow;
