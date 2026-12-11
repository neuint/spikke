import type { Section } from '@domain/record';
import type { Display } from '../enums';

export type WordViewState = {
  display: Display;
  section: Section;
  /**
   * The word the list was last sent to, and a number that changes with every time it was sent,
   * so that going to the same word twice scrolls twice.
   */
  anchor: { word: number; serial: number };
};
