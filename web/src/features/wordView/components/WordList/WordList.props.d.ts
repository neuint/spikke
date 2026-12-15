import type { Word } from '../../utils/words';

export type WordListProps = {
  /** Words in the section. */
  total: number;
  /** Word `index`, or `undefined` while it isn't read yet. */
  wordAt: (index: number) => Word | undefined;
  /** What a word holds, in words. */
  describe: (word: Word) => string;
  /** Whether a word is a part of what is selected. */
  isSelected: (word: Word) => boolean;
  /** The word the list is sent to: when `serial` changes, it becomes the first row. */
  anchor: { word: number; serial: number };
  /** Told the first word in view whenever it changes, so its words can be read. */
  onFirst: (first: number) => void;
  onSelect: (word: Word) => void;
};
