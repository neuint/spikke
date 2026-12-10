import type { ViewMode } from '../enums';

export type SpaceViewState = {
  mode: ViewMode;
  /** How far dimensions 3 and 4 are turned into view, in degrees, 0 to 90. */
  angleDegrees: number;
  /** The shown coordinate of dimension 3 and of dimension 4 in slice mode. */
  slice: [number, number];
  /** Index of the selected neuron, or null. */
  selected: number | null;
};
