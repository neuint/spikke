import type { ChangeMoments } from '@domain/change';
import type { ProjectionMatrix, Sizes, Slice } from '@domain/space';
import type { NodeRange } from '../../utils/scene';

export type SpaceCanvasProps = {
  sizes: Sizes;
  matrix: ProjectionMatrix;
  slice: Slice;
  /**
   * The nodes no reachable machine holds: drawn as hollow marks, so the gaps of a network
   * that is only partly reachable show.
   */
  missing?: NodeRange[];
  /** Output of each node, by index; 0 or missing means it did not fire. */
  outputs: number[];
  selected: number | null;
  /** Indices of the nodes the selected node's edges lead to. */
  targets: number[];
  onSelect: (index: number | null) => void;
  /** When nodes and edges last changed: what changed blinks for `BLINK_MS`. */
  moments?: ChangeMoments;
  /**
   * Told the nodes drawn one by one, as runs of consecutive indices, nearest to the centre of
   * the view first, once the view has been still for `REPORT_IN_VIEW_MS`; an empty list while
   * the view is a cloud.
   */
  onNodesInView?: (runs: NodeRange[]) => void;
};
