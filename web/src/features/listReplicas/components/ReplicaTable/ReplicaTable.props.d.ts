import type { Replica } from '@domain/replica';
import type { ReactNode } from 'react';

export type ReplicaTableProps = {
  replicas: Replica[];
  /** Key (`replicaKey`) of the chosen replica. */
  selectedKey?: string;
  /** Called with the key of the replica that is picked. */
  onSelect: (key: string) => void;
  /** What to show in the traffic column; the page decides, so this feature needs no other. */
  renderTraffic?: (replica: Replica) => ReactNode;
};
