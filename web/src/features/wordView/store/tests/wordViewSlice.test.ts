import { Section } from '@domain/record';
import { Display } from '../../enums';
import { resetWords, setDisplay, setWordSection, showWord, wordViewSlice } from '../wordViewSlice';

const reduce = wordViewSlice.reducer;

describe('wordViewSlice', () => {
  it('starts with the space and switches to the words', () => {
    expect(reduce(undefined, { type: 'none' }).display).toBe(Display.Space);
    expect(reduce(undefined, setDisplay(Display.Words)).display).toBe(Display.Words);
    expect(reduce(undefined, setWordSection(Section.Inboxes)).section).toBe(Section.Inboxes);
  });

  it('sends the list to a word, also to the same word twice', () => {
    let state = reduce(undefined, showWord(40.7));
    expect(state.anchor).toEqual({ word: 40, serial: 1 });
    state = reduce(state, showWord(40));
    expect(state.anchor).toEqual({ word: 40, serial: 2 });
    expect(reduce(state, showWord(-3)).anchor.word).toBe(0);
    expect(reduce(state, showWord(Number.NaN)).anchor.word).toBe(0);
    expect(reduce(state, resetWords()).anchor).toEqual({ word: 0, serial: 3 });
  });
});
