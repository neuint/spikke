import type { Section } from '@domain/record';

/** Records of one section of one replica, counted within its own file. */
export type BytesRequest = {
  /** The machine that holds the replica. */
  machine: string;
  replicaName: string;
  section: Section;
  /** Index of the first record. */
  first: number;
  /** Number of records. */
  count: number;
};

/** A run of records that one replica holds, or (`machine` null) that nobody holds. */
export type StitchedPiece = {
  machine: string | null;
  replicaName: string;
  first: number;
  count: number;
};

/** Records of a network-wide section, read from every part that holds some of them. */
export type StitchedRequest = {
  section: Section;
  /** Size of one record in bytes. */
  recordBytes: number;
  pieces: StitchedPiece[];
};
