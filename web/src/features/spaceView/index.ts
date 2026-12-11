export { MatrixView } from './components/MatrixView';
export { SpaceCanvas } from './components/SpaceCanvas';
export { ViewControls } from './components/ViewControls';
export { MAX_NEURONS_DRAWN } from './constants';
export { ViewMode } from './enums';
export {
  resetView,
  selectNeuron,
  selectSpaceView,
  setAngleDegrees,
  setMode,
  setSliceCoordinate,
} from './store';
export { type NeuronRange, sliceOf, strideFor } from './utils/scene';
