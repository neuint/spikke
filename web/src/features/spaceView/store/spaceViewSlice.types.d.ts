import type { ViewMode } from '../enums';

export type SpaceViewState = {
  mode: ViewMode;
  /** How far the dimensions past the third are turned into view, in degrees, 0 to 90. */
  angleDegrees: number;
  /** In slice mode, the shown coordinate of dimension 3, of dimension 4 and so on; 0 if absent. */
  slice: number[];
  /** Index of the selected neuron, or null. */
  selected: number | null;
};
