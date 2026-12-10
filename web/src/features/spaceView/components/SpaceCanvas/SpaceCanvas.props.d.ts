import type { ProjectionMatrix, Sizes, Slice } from '@domain/space';

export type SpaceCanvasProps = {
  sizes: Sizes;
  matrix: ProjectionMatrix;
  slice: Slice;
  /** Output of each drawn neuron, by index; 0 or missing means it did not fire. */
  outputs: number[];
  selected: number | null;
  /** Indices of the neurons the selected neuron's synapses lead to. */
  targets: number[];
  onSelect: (index: number | null) => void;
};
