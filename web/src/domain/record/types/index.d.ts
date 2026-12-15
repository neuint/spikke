import type { Position } from '@domain/space';
import type { FieldKind } from '../enums';

export type Neuron = {
  version: number;
  info: number[];
};

export type Synapse = {
  version: number;
  to: Position;
  info: number[];
};

/** A run of bytes inside one record that belongs together. */
export type Field = {
  kind: FieldKind;
  from: number;
  to: number;
};
