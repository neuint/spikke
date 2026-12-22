/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { FIRED, PULSE } from '../sections/quick/pulse';

const MODEL = resolve(__dirname, '../../../../../rust/tests/models/pulse.wesl');

describe('the quick start', () => {
  it('shows the model of rust/tests/models/pulse.wesl, character for character', () => {
    // The end-to-end test `the_quick_start_pulse_travels_around_its_ring` runs that file as the
    // quick start says, so what the guide tells a reader to save is what was tested.
    expect(`${PULSE}\n`).toBe(readFileSync(MODEL, 'utf8'));
  });

  it('prints a pulse that goes one neuron further in every tick', () => {
    const rows = FIRED.split('\n');
    expect(rows).toHaveLength(12);
    expect(rows[0]).toBe('1 0 0 0 0 0 0 0');
    expect(rows[7]).toBe('0 0 0 0 0 0 0 1');
    expect(rows[8]).toBe(rows[0]);
    expect(rows[11]).toBe('0 0 0 1 0 0 0 0');
  });
});
