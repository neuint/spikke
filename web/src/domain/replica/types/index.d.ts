import type { Sizes } from '@domain/space';
import type { ReplicaState } from '../enums';

/** A replica running on this machine, or a graph file no replica holds. */
export type Replica = {
  name: string;
  shard: number;
  file: string;
  tier: string;
  adapter: string;
  tick: number;
  state: ReplicaState;
  running: boolean;
  sizes: Sizes;
  edgesPerNode: number;
  channels: number;
};
