import { Section } from '@domain/record';

/** A word of a GPU buffer: the buffers are arrays of `u32`. */
export const WORD_BYTES = 4;

/** Height of one row of the list and of the list itself, in pixels. */
export const ROW_HEIGHT = 24;
export const LIST_HEIGHT = 480;

/**
 * The tallest the scrolled area gets. Browsers stop at a few tens of millions of pixels, and a
 * network has more words than that: past this height the scroll bar moves by a share of the
 * section, not by pixels.
 */
export const MAX_SCROLL_HEIGHT = 6_000_000;

/**
 * Words are asked for in blocks that start at a multiple of `BLOCK_WORDS`, two blocks at a
 * time, so a scroll within a block asks for nothing new. A block must be taller than the list.
 */
export const BLOCK_WORDS = 64;

/** How often the words are read again while a replica runs. */
export const WORDS_POLLING_INTERVAL = 1000;

/** How long a byte that changed stays marked. */
export const CHANGE_SHOWN_MS = 2500;

export const SECTION_LABELS: Record<Section, string> = {
  [Section.Neurons]: 'Neurons',
  [Section.Synapses]: 'Synapses',
  [Section.Inboxes]: 'Inboxes',
  [Section.Outputs]: 'Outputs',
};
