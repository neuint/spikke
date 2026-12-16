/** A synapse that leads somewhere else now: its source neuron and its new target, network-wide. */
export type Move = { source: number; target: number };

/** What changed between two reads of the same records. */
export type Changes = {
  /** Neurons whose node record changed in a selected info byte. */
  neurons: number[];
  /** Neurons one of whose synapses changed in a selected info byte. */
  sources: number[];
  /** Synapses whose `to` changed. */
  moves: Move[];
};

/** When each neuron and synapse last changed, in milliseconds since the epoch. */
export type ChangeMoments = {
  /** By neuron index: its node record. */
  neuron: ReadonlyMap<number, number>;
  /** By neuron index: one of its synapses' info. */
  synapse: ReadonlyMap<number, number>;
  /** Synapses that moved, oldest first. */
  moves: readonly (Move & { at: number })[];
};
