/** An edge as it is drawn: a line from its source node to its target now, network-wide. */
export type Edge = { source: number; target: number };

/** What changed between two reads of the same records. */
export type Changes = {
  /** Nodes whose record changed in a selected info byte. */
  nodes: number[];
  /** Edges whose record changed in a selected info byte. */
  edges: Edge[];
  /** Edges whose `to` changed. */
  moves: Edge[];
};

/** An edge that changed, and when, in milliseconds since the epoch. */
export type EdgeMoment = Edge & { at: number };

/** When each node and edge last changed, in milliseconds since the epoch. */
export type ChangeMoments = {
  /** By node index: its record. */
  node: ReadonlyMap<number, number>;
  /** Edges whose info changed, oldest first. */
  edges: readonly EdgeMoment[];
  /** Edges that moved, oldest first. */
  moves: readonly EdgeMoment[];
};
