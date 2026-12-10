import { formatPosition, indexOf, isInside, nodeCount, positionOf } from '../position';

// The same space as rust/tests/cli.rs: 7 x 11 x 13 = 1001 neurons.
const SIZES = [7, 11, 13];

describe('position', () => {
  it('counts the neurons of a space', () => {
    expect(nodeCount(SIZES)).toBe(1001);
    expect(nodeCount([65536, 65536, 16])).toBe(68719476736);
  });

  it('numbers positions with dimension 0 least significant', () => {
    expect(positionOf(SIZES, 0)).toEqual([0, 0, 0, 0, 0]);
    expect(positionOf(SIZES, 6)).toEqual([6, 0, 0, 0, 0]);
    expect(positionOf(SIZES, 7)).toEqual([0, 1, 0, 0, 0]);
    expect(positionOf(SIZES, 77)).toEqual([0, 0, 1, 0, 0]);
    expect(positionOf(SIZES, 1000)).toEqual([6, 10, 12, 0, 0]);
  });

  it('turns every position back into its index', () => {
    for (let index = 0; index < 1001; index++) {
      expect(indexOf(SIZES, positionOf(SIZES, index))).toBe(index);
    }
  });

  it('knows what is inside the space', () => {
    expect(isInside(SIZES, [6, 10, 12, 0, 0])).toBe(true);
    expect(isInside(SIZES, [7, 0, 0, 0, 0])).toBe(false);
    expect(isInside(SIZES, [0, 0, 0, 1, 0])).toBe(false);
  });

  it('prints only the dimensions that exist', () => {
    expect(formatPosition(SIZES, [1, 2, 3, 0, 0])).toBe('(1, 2, 3)');
  });
});
