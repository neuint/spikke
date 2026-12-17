/** A synapse as it is drawn: a line from its source neuron to its target now, network-wide. */
export type Synapse = { source: number; target: number };

/** What changed between two reads of the same records. */
export type Changes = {
  /** Neurons whose node record changed in a selected info byte. */
  neurons: number[];
  /** Synapses whose record changed in a selected info byte. */
  synapses: Synapse[];
  /** Synapses whose `to` changed. */
  moves: Synapse[];
};

/** A synapse that changed, and when, in milliseconds since the epoch. */
export type SynapseMoment = Synapse & { at: number };

/** When each neuron and synapse last changed, in milliseconds since the epoch. */
export type ChangeMoments = {
  /** By neuron index: its node record. */
  neuron: ReadonlyMap<number, number>;
  /** Synapses whose info changed, oldest first. */
  synapses: readonly SynapseMoment[];
  /** Synapses that moved, oldest first. */
  moves: readonly SynapseMoment[];
};
