import {
  COORDINATE_BYTES,
  EDGE_INFO_BYTES,
  EDGE_VERSION_BYTES,
  HEADER_BYTES,
  INBOX_CHANNEL_BYTES,
  NODE_BYTES,
  NODE_VERSION_BYTES,
  OUTPUT_BYTES,
} from '../constants';
import { FieldKind, Section } from '../enums';
import type { Field } from '../types';

/** Bytes of a synapse's "to" in a space of `dimensions` dimensions: a u16 for each. */
export function edgeToBytes(dimensions: number): number {
  return COORDINATE_BYTES * dimensions;
}

/** Bytes of a synapse record in a space of `dimensions` dimensions: 8 in a line, 16 in 5. */
export function edgeBytes(dimensions: number): number {
  return EDGE_VERSION_BYTES + edgeToBytes(dimensions) + EDGE_INFO_BYTES;
}

/** Size of one record of `section`, for `channels` inbox channels and `dimensions` dimensions. */
export function recordBytes(section: Section, channels: number, dimensions: number): number {
  switch (section) {
    case Section.Neurons:
      return NODE_BYTES;
    case Section.Synapses:
      return edgeBytes(dimensions);
    case Section.Inboxes:
      return INBOX_CHANNEL_BYTES * channels;
    case Section.Outputs:
      return OUTPUT_BYTES;
  }
}

export function recordFields(section: Section, channels: number, dimensions: number): Field[] {
  switch (section) {
    case Section.Neurons:
      return [
        { kind: FieldKind.Version, from: 0, to: NODE_VERSION_BYTES },
        { kind: FieldKind.Info, from: NODE_VERSION_BYTES, to: NODE_BYTES },
      ];
    case Section.Synapses: {
      const toEnd = EDGE_VERSION_BYTES + edgeToBytes(dimensions);
      return [
        { kind: FieldKind.Version, from: 0, to: EDGE_VERSION_BYTES },
        { kind: FieldKind.To, from: EDGE_VERSION_BYTES, to: toEnd },
        { kind: FieldKind.Info, from: toEnd, to: edgeBytes(dimensions) },
      ];
    }
    case Section.Inboxes: {
      const fields: Field[] = [];
      for (let channel = 0; channel < channels; channel++) {
        const from = channel * INBOX_CHANNEL_BYTES;
        fields.push({ kind: FieldKind.Value, from, to: from + INBOX_CHANNEL_BYTES });
      }
      return fields;
    }
    case Section.Outputs:
      return [{ kind: FieldKind.Value, from: 0, to: OUTPUT_BYTES }];
  }
}

/** Offset of neuron `index` in a graph file. */
export function neuronFileOffset(index: number): number {
  return HEADER_BYTES + index * NODE_BYTES;
}

/** Offset of synapse `index` in a graph file with `nodes` neurons in `dimensions` dimensions. */
export function synapseFileOffset(nodes: number, index: number, dimensions: number): number {
  return HEADER_BYTES + nodes * NODE_BYTES + index * edgeBytes(dimensions);
}

/** The neuron a synapse leaves from: it follows from the synapse's index. */
export function synapseFrom(index: number, edgesPerNode: number): number {
  return Math.floor(index / edgesPerNode);
}

/** Cuts a byte range into records of `size` bytes; a trailing partial record is dropped. */
export function splitRecords(bytes: number[], size: number): number[][] {
  const records: number[][] = [];
  // A section without records (inboxes of a file that can't be read: 0 channels) has nothing to cut.
  if (size <= 0) return records;
  for (let at = 0; at + size <= bytes.length; at += size) records.push(bytes.slice(at, at + size));
  return records;
}
