import type { ChangeGlowState } from '../../store';

export type ChangeControlsProps = {
  state: ChangeGlowState;
  /** Why nothing glows, or null when changes are being watched. */
  status: string | null;
  onNodeByte: (byte: number) => void;
  onEdgeByte: (byte: number) => void;
  onNodeBytes: (bytes: number[]) => void;
  onEdgeBytes: (bytes: number[]) => void;
  onTo: (on: boolean) => void;
};
