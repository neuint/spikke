import type { Position } from '@domain/space';
import { EDGE_TO_BYTES, EDGE_VERSION_BYTES, NODE_VERSION_BYTES } from '../constants';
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

export function decodeSynapse(record: number[]): Synapse {
  const to: Position = [0, 0, 0, 0, 0];
  for (let dimension = 0; dimension < 5; dimension++) {
    to[dimension] = readU16(record, EDGE_VERSION_BYTES + 2 * dimension);
  }
  return { version: record[0], to, info: record.slice(EDGE_VERSION_BYTES + EDGE_TO_BYTES) };
}
