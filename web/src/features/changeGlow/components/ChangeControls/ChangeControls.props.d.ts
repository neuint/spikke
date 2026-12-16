import type { ChangeGlowState } from '../../store';

export type ChangeControlsProps = {
  state: ChangeGlowState;
  /** Why nothing glows, or null when changes are being watched. */
  status: string | null;
  onNeuronByte: (byte: number) => void;
  onSynapseByte: (byte: number) => void;
  onNeuronBytes: (bytes: number[]) => void;
  onSynapseBytes: (bytes: number[]) => void;
  onTo: (on: boolean) => void;
};
