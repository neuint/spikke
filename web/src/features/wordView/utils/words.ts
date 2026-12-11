import { type Field, type FieldKind, Section } from '@domain/record';
import { BLOCK_WORDS, WORD_BYTES } from '../constants';

/** Words a section of `records` records of `recordBytes` bytes takes: the last may be partial. */
export function wordCount(records: number, recordBytes: number): number {
  return Math.ceil((records * recordBytes) / WORD_BYTES);
}

/** Which rows of a list of `total` rows are in view, and how far the first is moved up. */
export type ListWindow = {
  /** Index of the first row in view. */
  first: number;
  /** Rows to draw: those in view, and one more that is cut off at the bottom. */
  count: number;
  /** Pixels the rows are moved by, 0 or less: the part of the first row above the view. */
  shift: number;
};

/** Height of the scrolled area of a list of `total` rows. */
export function scrollHeight(total: number, rowHeight: number, maxHeight: number): number {
  return Math.min(total * rowHeight, maxHeight);
}

/**
 * The rows in view at `scrollTop`. A list short enough scrolls by pixels. One whose rows are
 * taller together than `maxHeight` can't: there the scroll bar's place is a share of the list,
 * and rows change whole.
 */
export function listWindow(
  scrollTop: number,
  total: number,
  rowHeight: number,
  viewHeight: number,
  maxHeight: number,
): ListWindow {
  const inView = Math.ceil(viewHeight / rowHeight);
  const lastFirst = Math.max(0, total - Math.floor(viewHeight / rowHeight));
  const scrolled = Math.max(0, scrollTop);
  let first: number;
  let shift = 0;
  if (total * rowHeight <= maxHeight) {
    first = Math.min(lastFirst, Math.floor(scrolled / rowHeight));
    // At the very end the last row may be cut off at the top, never the list at the bottom.
    shift = -Math.min(scrolled - first * rowHeight, rowHeight);
  } else {
    const share = Math.min(1, scrolled / (maxHeight - viewHeight));
    first = Math.round(share * lastFirst);
  }
  return { first, count: Math.max(0, Math.min(inView + 1, total - first)), shift };
}

/** Where to scroll a list so that row `row` is its first: the inverse of `listWindow`. */
export function scrollTopOf(
  row: number,
  total: number,
  rowHeight: number,
  viewHeight: number,
  maxHeight: number,
): number {
  const lastFirst = Math.max(0, total - Math.floor(viewHeight / rowHeight));
  const first = Math.max(0, Math.min(row, lastFirst));
  if (total * rowHeight <= maxHeight) return first * rowHeight;
  return lastFirst === 0 ? 0 : (first / lastFirst) * (maxHeight - viewHeight);
}

/** The records that hold a run of words, and where the words start in them. */
export type WordRange = {
  /** The first word asked for: a multiple of `BLOCK_WORDS`. */
  firstWord: number;
  /** Index of the first record to read, within the whole section. */
  firstRecord: number;
  /** Records to read. */
  records: number;
  /** Bytes of the first record that come before `firstWord`. */
  skip: number;
};

/**
 * The records to read to show the words from `first` on: two blocks of words from the start of
 * the block `first` is in, in a section of `totalRecords` records of `recordBytes` bytes.
 */
export function wordRange(first: number, recordBytes: number, totalRecords: number): WordRange {
  const firstWord = Math.floor(first / BLOCK_WORDS) * BLOCK_WORDS;
  if (recordBytes <= 0) return { firstWord, firstRecord: 0, records: 0, skip: 0 };
  const firstByte = firstWord * WORD_BYTES;
  const endByte = firstByte + 2 * BLOCK_WORDS * WORD_BYTES;
  const firstRecord = Math.min(totalRecords, Math.floor(firstByte / recordBytes));
  const endRecord = Math.min(totalRecords, Math.ceil(endByte / recordBytes));
  return {
    firstWord,
    firstRecord,
    records: endRecord - firstRecord,
    skip: firstByte - firstRecord * recordBytes,
  };
}

/** One byte of a word: its value, what it is a part of, and whether it changed a moment ago. */
export type WordByte = {
  value: number;
  kind: FieldKind;
  /** Whether it is the first byte of a record. */
  starts: boolean;
  changed: boolean;
};

export type Word = {
  /** Index of the word in its section. */
  index: number;
  /** Its bytes in the order they are stored: fewer than 4 only at the end of a section. */
  bytes: WordByte[];
  /** The word as the GPU reads it, little-endian; the bytes a section doesn't have are 0. */
  value: number;
  /** The records its bytes are parts of: one, or two when a record ends inside it. */
  firstRecord: number;
  lastRecord: number;
};

/** What byte `at` of a record is a part of. */
function kindAt(fields: Field[], at: number): FieldKind {
  const field = fields.find(field => at >= field.from && at < field.to);
  return (field ?? fields[fields.length - 1]).kind;
}

/**
 * Word `index` of a section, cut out of `bytes`, which are the section's bytes from byte
 * `firstByte` on. `undefined` when `bytes` doesn't hold its first byte.
 */
export function wordAt(
  index: number,
  bytes: number[],
  firstByte: number,
  recordBytes: number,
  fields: Field[],
  changed: ReadonlySet<number>,
): Word | undefined {
  const from = index * WORD_BYTES;
  const at = from - firstByte;
  if (at < 0 || at >= bytes.length || recordBytes <= 0 || fields.length === 0) return undefined;
  const parts: WordByte[] = [];
  let value = 0;
  for (let k = 0; k < WORD_BYTES && at + k < bytes.length; k++) {
    const inRecord = (from + k) % recordBytes;
    parts.push({
      value: bytes[at + k],
      kind: kindAt(fields, inRecord),
      starts: inRecord === 0,
      changed: changed.has(from + k),
    });
    value += bytes[at + k] * 2 ** (8 * k);
  }
  return {
    index,
    bytes: parts,
    value,
    firstRecord: Math.floor(from / recordBytes),
    lastRecord: Math.floor((from + parts.length - 1) / recordBytes),
  };
}

/** The neuron a record of `section` belongs to; a neuron has `edgesPerNode` synapses. */
export function neuronOf(section: Section, record: number, edgesPerNode: number): number {
  return section === Section.Synapses ? Math.floor(record / Math.max(1, edgesPerNode)) : record;
}

/** In words what a word holds: "neuron 12", "neurons 12–13", "synapse 2 of neuron 7". */
export function describeWord(word: Word, section: Section, edgesPerNode: number): string {
  const name = (record: number) => {
    if (section !== Section.Synapses) return String(record);
    const neuron = neuronOf(section, record, edgesPerNode);
    return `${record - neuron * Math.max(1, edgesPerNode)} of neuron ${neuron}`;
  };
  const noun = {
    [Section.Neurons]: 'neuron',
    [Section.Synapses]: 'synapse',
    [Section.Inboxes]: 'inbox of neuron',
    [Section.Outputs]: 'output of neuron',
  }[section];
  if (word.firstRecord === word.lastRecord) return `${noun} ${name(word.firstRecord)}`;
  return section === Section.Synapses
    ? `synapses ${name(word.firstRecord)} and ${name(word.lastRecord)}`
    : `neurons ${word.firstRecord}–${word.lastRecord}`;
}

/** Bytes of a section as they were read: from byte `first` of the section on. */
export type Read = { first: number; bytes: number[] };

/**
 * The bytes of the section that `now` holds another value for than `before` did: their indices
 * in the section. Bytes only one of the two holds didn't change, they came into view.
 */
export function changedBytes(before: Read | null, now: Read): number[] {
  if (!before) return [];
  const from = Math.max(before.first, now.first);
  const to = Math.min(before.first + before.bytes.length, now.first + now.bytes.length);
  const changed: number[] = [];
  for (let at = from; at < to; at++) {
    if (before.bytes[at - before.first] !== now.bytes[at - now.first]) changed.push(at);
  }
  return changed;
}
