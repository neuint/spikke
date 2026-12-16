import type { ChangeMoments } from '@domain/change';
import type { ProjectionMatrix, Sizes, Slice } from '@domain/space';
import type { NeuronRange } from '../../utils/scene';

export type SpaceCanvasProps = {
  sizes: Sizes;
  matrix: ProjectionMatrix;
  slice: Slice;
  /**
   * The neurons no reachable machine holds: drawn as hollow marks, so the gaps of a network
   * that is only partly reachable show.
   */
  missing?: NeuronRange[];
  /** Output of each neuron, by index; 0 or missing means it did not fire. */
  outputs: number[];
  selected: number | null;
  /** Indices of the neurons the selected neuron's synapses lead to. */
  targets: number[];
  onSelect: (index: number | null) => void;
  /** When neurons and synapses last changed: what changed glows, fading over `FADE_MS`. */
  moments?: ChangeMoments;
  /**
   * Told the neurons drawn one by one, as runs of consecutive indices, nearest to the centre of
   * the view first, once the view has been still for `REPORT_IN_VIEW_MS`; an empty list while
   * the view is a cloud.
   */
  onNeuronsInView?: (runs: NeuronRange[]) => void;
};
