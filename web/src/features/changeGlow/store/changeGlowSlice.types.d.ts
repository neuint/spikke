/** Which changes glow: info bytes of neurons and of synapses (sorted), and moves of synapses. */
export type ChangeGlowState = {
  neuronBytes: number[];
  synapseBytes: number[];
  to: boolean;
};
