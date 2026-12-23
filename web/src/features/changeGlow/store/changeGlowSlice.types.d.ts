/** Which changes glow: info bytes of nodes and of edges (sorted), and moves of edges. */
export type ChangeGlowState = {
  nodeBytes: number[];
  edgeBytes: number[];
  to: boolean;
};
