import { ViewMode } from '../../enums';
import {
  resetView,
  selectNeuron,
  setAngleDegrees,
  setMode,
  setSliceCoordinate,
  spaceViewSlice,
} from '../spaceViewSlice';

const reduce = spaceViewSlice.reducer;

describe('spaceViewSlice', () => {
  it('keeps the angle between 0 and 90 degrees', () => {
    expect(reduce(undefined, setAngleDegrees(200)).angleDegrees).toBe(90);
    expect(reduce(undefined, setAngleDegrees(-1)).angleDegrees).toBe(0);
  });

  it('sets one hidden coordinate without touching the other', () => {
    let state = reduce(undefined, setSliceCoordinate({ hidden: 0, value: 3 }));
    state = reduce(state, setSliceCoordinate({ hidden: 1, value: 2 }));
    expect(state.slice).toEqual([3, 2]);
    // A space has any number of dimensions: the ones between are 0 until they are set.
    state = reduce(state, setSliceCoordinate({ hidden: 4, value: 7 }));
    expect(state.slice).toEqual([3, 2, 0, 0, 7]);
  });

  it('forgets everything on reset', () => {
    let state = reduce(undefined, setMode(ViewMode.Slice));
    state = reduce(state, selectNeuron(5));
    state = reduce(state, resetView());
    expect(state).toMatchObject({ mode: ViewMode.Turn, selected: null });
  });
});
