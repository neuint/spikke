import type { Position } from '@domain/space';
import {
  COORDINATE_BYTES,
  EDGE_INFO_BYTES,
  EDGE_VERSION_BYTES,
  NODE_VERSION_BYTES,
} from '../constants';
import type { Neuron, Synapse } from '../types';

export function readU16(bytes: number[], at: number): number {
  return bytes[at] | (bytes[at + 1] << 8);
}

export function readU32(bytes: number[], at: number): number {
  return (bytes[at] | (bytes[at + 1] << 8) | (bytes[at + 2] << 16) | (bytes[at + 3] << 24)) >>> 0;
}

export function readI32(bytes: number[], at: number): number {
  return readU32(bytes, at) | 0;
}

export function decodeNeuron(record: number[]): Neuron {
  return { version: record[0], info: record.slice(NODE_VERSION_BYTES) };
}

/**
 * Decodes a synapse record. Its "to" holds a coordinate for each dimension the space uses, which
 * follows from the record's length; the other coordinates are 0.
 */
export function decodeSynapse(record: number[]): Synapse {
  const infoAt = record.length - EDGE_INFO_BYTES;
  const to: Position = [0, 0, 0, 0, 0];
  const stored = Math.min(to.length, Math.floor((infoAt - EDGE_VERSION_BYTES) / COORDINATE_BYTES));
  for (let dimension = 0; dimension < stored; dimension++) {
    to[dimension] = readU16(record, EDGE_VERSION_BYTES + COORDINATE_BYTES * dimension);
  }
  return { version: record[0], to, info: record.slice(infoAt) };
}
