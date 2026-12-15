import { positionOf } from './space';

// The synapseTarget section of one file, byte for byte, as rust/src/domain/synapse_target/ keeps it:
// a u64 free pointer, a u64 head for each neuron of the file, then the heap of entries. An entry
// is the source's coordinates (a u16 each, dimension 0 first), the synapse's index among its
// source's synapses (a u32, NO_INDEX for one added by connect) and a u64 link to the next entry
// of the same list, 0 for the last. All little-endian. Small sections only: the guide's lab and
// the coverage pictures use it, with numbers, not bigints.

/** Bytes of the free pointer: the heads start after it. */
export const HEADS_START = 8;
/** Bytes of a link, a head or the free pointer. */
export const LINK_BYTES = 8;
/** Bytes of an entry's synapse index. */
export const INDEX_BYTES = 4;
/** The index of a synapse added by `connect`, which is none of its source's synapses. */
export const NO_INDEX = 0xffffffff;

/** Bytes of an entry in a space of `dimensions` dimensions: 2·D + 12. */
export const entryBytes = (dimensions: number) => 2 * dimensions + INDEX_BYTES + LINK_BYTES;

/** Bytes of the free pointer and the heads of `nodes` neurons: where the heap starts. */
export const headsBytes = (nodes: number) => HEADS_START + LINK_BYTES * nodes;

/** One entry of a list: the source's index in the space and which of its synapses it is. */
export type Entry = { source: number; index: number };

/** Where an append or a remove wrote: the entry's byte and that of the link that changed. */
export type Linked = { entry: number; link: number };

/** A change of where synapse `index` of neuron `source` leads, made in a tick: `by` is the
 * neuron that asked and its `k` for an edit, none for the synapse's own result. Indices are in
 * the space. */
export type DestinationChange = {
  source: number;
  index: number;
  by?: [requester: number, k: number];
  destination: number;
};

/** A synapse a neuron asked to add with `connect`: from `source` to `to`, in the space. */
export type Connect = { source: number; to: number };

/** What a barrier changed: every link it wrote, removals first, and whether it compacted. */
export type Applied = { removed: Linked[]; appended: Linked[]; compacted: boolean };

const compare = (a: number[], b: number[]) => {
  for (let k = 0; k < Math.max(a.length, b.length); k++) {
    const left = a[k] ?? -1;
    const right = b[k] ?? -1;
    if (left !== right) return left - right;
  }
  return 0;
};

/** Where each synapse ends after `changes`: the last change of each in the edit rule's order (by
 * source, index, then its own result first and the edits by requester and k). */
export function finalDestinations(changes: DestinationChange[]): DestinationChange[] {
  const key = (change: DestinationChange) => [
    change.source,
    change.index,
    ...(change.by ? [change.by[0], change.by[1]] : []),
  ];
  const sorted = [...changes].sort((a, b) => compare(key(a), key(b)));
  const finals: DestinationChange[] = [];
  for (const change of sorted) {
    const last = finals[finals.length - 1];
    if (last && last.source === change.source && last.index === change.index) {
      finals[finals.length - 1] = change;
    } else finals.push(change);
  }
  return finals;
}

/** The synapseTarget section of a file of `nodes` neurons, from neuron `firstNode` of a space of
 * these `sizes`. */
export class SynapseTargets {
  readonly sizes: number[];
  readonly nodes: number;
  readonly firstNode: number;
  bytes: number[];

  constructor(sizes: number[], nodes: number, firstNode = 0) {
    this.sizes = sizes;
    this.nodes = nodes;
    this.firstNode = firstNode;
    this.bytes = Array(headsBytes(nodes)).fill(0);
    this.write(0, headsBytes(nodes));
  }

  /** A copy, to change without changing this one. */
  clone(): SynapseTargets {
    const copy = new SynapseTargets(this.sizes, this.nodes, this.firstNode);
    copy.bytes = [...this.bytes];
    return copy;
  }

  get entry(): number {
    return entryBytes(this.sizes.length);
  }

  /** Byte of an entry's link, from the entry's start. */
  get nextOffset(): number {
    return 2 * this.sizes.length + INDEX_BYTES;
  }

  read(at: number, bytes = LINK_BYTES): number {
    let value = 0;
    for (let k = bytes - 1; k >= 0; k--) value = value * 256 + this.bytes[at + k];
    return value;
  }

  private write(at: number, value: number, bytes = LINK_BYTES) {
    let rest = value;
    for (let k = 0; k < bytes; k++) {
      this.bytes[at + k] = rest % 256;
      rest = Math.floor(rest / 256);
    }
  }

  /** The free pointer: the bytes in use. */
  used(): number {
    return this.read(0);
  }

  /** The byte of the head of the list of record `record`. */
  headOf(record: number): number {
    return HEADS_START + LINK_BYTES * record;
  }

  entryAt(at: number): Entry {
    const coordinates = this.sizes.map((_, d) => this.read(at + 2 * d, 2));
    let source = 0;
    for (let d = this.sizes.length - 1; d >= 0; d--)
      source = source * this.sizes[d] + coordinates[d];
    return { source, index: this.read(at + 2 * this.sizes.length, INDEX_BYTES) };
  }

  /** The bytes of the entries of the list of record `record`, in list order. */
  places(record: number): number[] {
    const places: number[] = [];
    for (let at = this.read(this.headOf(record)); at !== 0; at = this.read(at + this.nextOffset)) {
      places.push(at);
    }
    return places;
  }

  /** The list of record `record`, in the order it was appended. */
  entries(record: number): Entry[] {
    return this.places(record).map(at => this.entryAt(at));
  }

  /** Adds the synapse `index` of `source` to the end of the list of record `record`. */
  append(record: number, source: number, index: number): Linked {
    let link = this.headOf(record);
    for (let next = this.read(link); next !== 0; next = this.read(link)) {
      link = next + this.nextOffset;
    }
    const entry = this.used();
    this.bytes.push(...Array(this.entry).fill(0));
    positionOf(this.sizes, source).forEach((coordinate, d) => {
      this.write(entry + 2 * d, coordinate, 2);
    });
    this.write(entry + 2 * this.sizes.length, index, INDEX_BYTES);
    this.write(link, entry);
    this.write(0, entry + this.entry);
    return { entry, link };
  }

  /** Takes the first entry of the list of record `record` with this source and index out: the
   * link that pointed at it gets its own link, and its bytes become zeros, a hole. */
  remove(record: number, source: number, index: number): Linked | undefined {
    let link = this.headOf(record);
    for (let entry = this.read(link); entry !== 0; entry = this.read(link)) {
      const found = this.entryAt(entry);
      if (found.source === source && found.index === index) {
        this.write(link, this.read(entry + this.nextOffset));
        this.bytes.fill(0, entry, entry + this.entry);
        return { entry, link };
      }
      link = entry + this.nextOffset;
    }
    return undefined;
  }

  /** Entries the lists hold. */
  live(): number {
    let count = 0;
    for (let record = 0; record < this.nodes; record++) count += this.places(record).length;
    return count;
  }

  liveBytes(): number {
    return this.live() * this.entry;
  }

  /** Bytes of the heap no list uses: the holes the removes left. */
  holesBytes(): number {
    return this.used() - headsBytes(this.nodes) - this.liveBytes();
  }

  /** The record whose list holds synapse `index` of `source` (the `located` map's answer). */
  located(source: number, index: number): number | undefined {
    for (let record = 0; record < this.nodes; record++) {
      if (this.entries(record).some(e => e.source === source && e.index === index)) return record;
    }
    return undefined;
  }

  /** The barrier: every synapse whose final destination isn't the list that holds it leaves it,
   * then every one that ends in a neuron of this file joins its list, with the connects, by source
   * and then index (a connect's NO_INDEX after its source's synapses). Last, when the holes take
   * more bytes than the entries, the heap is compacted. */
  applyBarrier(changes: DestinationChange[], connects: Connect[] = []): Applied {
    const removed: Linked[] = [];
    const joins: [source: number, index: number, record: number][] = [];
    for (const { source, index, destination } of finalDestinations(changes)) {
      const now = this.located(source, index);
      const inFile = destination >= this.firstNode && destination < this.firstNode + this.nodes;
      const wanted = inFile ? destination - this.firstNode : undefined;
      if (now !== undefined && wanted !== now) {
        const linked = this.remove(now, source, index);
        if (linked) removed.push(linked);
      }
      if (wanted !== undefined && wanted !== now) joins.push([source, index, wanted]);
    }
    for (const connect of connects)
      joins.push([connect.source, NO_INDEX, connect.to - this.firstNode]);
    joins.sort((a, b) => compare(a, b));
    const appended = joins.map(([source, index, record]) => this.append(record, source, index));
    const compacted = this.holesBytes() > this.liveBytes();
    if (compacted) this.compact();
    return { removed, appended, compacted };
  }

  /** Writes the heap again with no holes: every list in record order, its entries in list order. */
  compact() {
    this.bytes = this.view(0, this.nodes);
  }

  /** The view of records `first..first + count` (`view`) as a section of its own, to read. */
  chunkView(first: number, count: number): SynapseTargets {
    const view = new SynapseTargets(this.sizes, count, this.firstNode + first);
    view.bytes = this.view(first, count);
    return view;
  }

  /** The lists of records `first..first + count` in the layout of the section made for them
   * alone, with no hole: the view of a chunk the GPU holds. Bytes 0..8 hold its length. */
  view(first: number, count: number): number[] {
    const view = new SynapseTargets(this.sizes, count, this.firstNode + first);
    for (let j = 0; j < count; j++) {
      for (const at of this.places(first + j)) {
        const entry = this.entryAt(at);
        view.append(j, entry.source, entry.index);
      }
    }
    return view.bytes;
  }
}
