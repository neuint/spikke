import type { Replica } from '@domain/replica';
import type { Sizes } from '@domain/space';

/** A machine a monitor knows: itself, or a peer it reaches over the encrypted link. */
export type Machine = {
  name: string;
  /** `host:port` of a peer's link listener; empty for the machine asked. */
  address: string;
  /** Its public key, `ed25519:…`; empty for a monitor without an identity. */
  key: string;
  /** Whether this is the machine whose monitor was asked. */
  local: boolean;
  reachable: boolean;
  /** Why it can't be reached, or null. */
  error: string | null;
};

/** One network, put together from the parts that reachable machines hold. */
export type Network = {
  id: string;
  sizes: Sizes;
  edgesPerNode: number;
  shardCount: number;
  /** Neurons in the whole space. */
  nodeCount: number;
  /** One readable part per shard that some machine holds, in the order of their neurons. */
  parts: Replica[];
  /** The shards no reachable machine holds. */
  missing: number[];
};

/** A run of records of a network-wide section that one part holds, or that nobody holds. */
export type Piece = {
  /** The part that holds the records, or null for a gap. */
  part: Replica | null;
  /** Index of the first record within the part's own section; 0 for a gap. */
  first: number;
  /** Number of records. */
  count: number;
};
