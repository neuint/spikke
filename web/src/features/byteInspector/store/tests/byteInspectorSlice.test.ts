import { Section } from '@domain/record/enums';
import {
  byteInspectorSlice,
  MAX_RECORDS_SHOWN,
  openRecord,
  setRange,
  setSection,
} from '../byteInspectorSlice';

const reduce = byteInspectorSlice.reducer;

describe('byteInspectorSlice', () => {
  it('starts at the first neurons', () => {
    const state = reduce(undefined, { type: 'init' });
    expect(state.section).toBe(Section.Neurons);
    expect(state.first).toBe(0);
  });

  it('goes back to the start when the section changes', () => {
    let state = reduce(undefined, setRange({ first: 100, count: 10 }));
    state = reduce(state, setSection(Section.Synapses));
    expect(state).toMatchObject({ section: Section.Synapses, first: 0, selected: 0 });
  });

  it('keeps a range within limits', () => {
    const state = reduce(undefined, setRange({ first: -5, count: 100000 }));
    expect(state.first).toBe(0);
    expect(state.count).toBe(MAX_RECORDS_SHOWN);
  });

  it('opens the page of records that holds the wanted one', () => {
    const state = reduce(undefined, openRecord({ section: Section.Neurons, index: 70 }));
    expect(state.first).toBe(64);
    expect(state.selected).toBe(70);
  });
});
