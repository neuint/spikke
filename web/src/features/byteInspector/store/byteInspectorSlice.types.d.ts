import type { Section } from '@domain/record';

export type ByteInspectorState = {
  section: Section;
  /** Index of the first record shown. */
  first: number;
  /** Number of records shown. */
  count: number;
  /** Index of the record whose fields are decoded, or null. */
  selected: number | null;
};
