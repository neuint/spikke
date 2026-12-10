import type { Section } from '@domain/record';

export type BytesRequest = {
  replicaName: string;
  section: Section;
  /** Index of the first record. */
  first: number;
  /** Number of records. */
  count: number;
};
