import type { Sizes } from '@domain/space';
import type { ReplicaState } from '../enums';

/**
 * A replica running on a machine, or a graph file no replica holds. It holds one part (shard) of
 * a network: `nodeCount` neurons of the space from neuron `firstNode` on.
 */
export type Replica = {
  name: string;
  /** The machine that holds it, by the name the monitor asked knows it under. */
  machine: string;
  /** Id of the network it is a part of; the same in every shard. Empty when unreadable. */
  network: string;
  /** Number of this shard, from 0. */
  shard: number;
  /** How many shards the network is split into. */
  shardCount: number;
  /** The neuron of the space that record 0 of this part is. */
  firstNode: number;
  /** Neurons in this part. */
  nodeCount: number;
  file: string;
  tier: string;
  adapter: string;
  tick: number;
  state: ReplicaState;
  running: boolean;
  /** The whole space of the network, not only this part's. */
  sizes: Sizes;
  edgesPerNode: number;
  /** Inbox channels per neuron, the model's; 0 for a file that can't be read. */
  channels: number;
  /** Why the file can't be read (missing, interrupted, held by a run), or null. */
  error: string | null;
};
