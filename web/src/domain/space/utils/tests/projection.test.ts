import { isOnSlice, project, projectionMatrix } from '../projection';

describe('projection', () => {
  it('is the identity on three dimensions', () => {
    const matrix = projectionMatrix(3, 1.2);
    expect(project(matrix, [3, 3, 3], [2, 0, 1, 0, 0])).toEqual([1, -1, 0]);
  });

  it('drops the hidden dimensions at angle 0', () => {
    const matrix = projectionMatrix(5, 0);
    const a = project(matrix, [3, 3, 3, 4, 4], [2, 1, 0, 0, 0]);
    const b = project(matrix, [3, 3, 3, 4, 4], [2, 1, 0, 3, 2]);
    expect(a).toEqual(b);
  });

  it('shows dimension 3 instead of dimension 0 at a quarter turn', () => {
    const matrix = projectionMatrix(4, Math.PI / 2);
    const low = project(matrix, [3, 3, 3, 5], [0, 1, 1, 0, 0]);
    const high = project(matrix, [3, 3, 3, 5], [2, 1, 1, 4, 0]);
    expect(low[0]).toBeCloseTo(2);
    expect(high[0]).toBeCloseTo(-2);
  });

  it('filters by slice', () => {
    expect(isOnSlice([1, 2, 3, 4, 0], [null, null, null, 4, null])).toBe(true);
    expect(isOnSlice([1, 2, 3, 3, 0], [null, null, null, 4, null])).toBe(false);
  });
});
