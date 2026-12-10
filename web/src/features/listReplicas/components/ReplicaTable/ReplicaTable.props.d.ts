import type { Replica } from '@domain/replica';
import type { ReactNode } from 'react';

export type ReplicaTableProps = {
  replicas: Replica[];
  selectedName?: string;
  onSelect: (name: string) => void;
  /** What to show in the traffic column; the page decides, so this feature needs no other. */
  renderTraffic?: (replica: Replica) => ReactNode;
};
