import { isOnSlice, project, projectionMatrix } from '../projection';

describe('projection', () => {
  it('is the identity on three dimensions', () => {
    const matrix = projectionMatrix(3, 1.2);
    expect(project(matrix, [3, 3, 3], [2, 0, 1])).toEqual([1, -1, 0]);
  });

  it('drops the hidden dimensions at angle 0', () => {
    const matrix = projectionMatrix(5, 0);
    const a = project(matrix, [3, 3, 3, 4, 4], [2, 1, 0, 0, 0]);
    const b = project(matrix, [3, 3, 3, 4, 4], [2, 1, 0, 3, 2]);
    expect(a).toEqual(b);
  });

  it('shows dimension 3 instead of dimension 0 at a quarter turn', () => {
    const matrix = projectionMatrix(4, Math.PI / 2);
    const low = project(matrix, [3, 3, 3, 5], [0, 1, 1, 0]);
    const high = project(matrix, [3, 3, 3, 5], [2, 1, 1, 4]);
    expect(low[0]).toBeCloseTo(2);
    expect(high[0]).toBeCloseTo(-2);
  });

  it('turns every dimension past the third into one of the three', () => {
    const matrix = projectionMatrix(8, 0.5);
    expect(matrix.map(row => row.length)).toEqual([8, 8, 8]);
    // Dimensions 3 and 6 into axis 0, 4 and 7 into axis 1, 5 into axis 2, each turned less.
    expect(matrix[0][3]).toBeCloseTo(-Math.sin(0.5));
    expect(matrix[1][4]).toBeCloseTo(-Math.sin(0.35));
    expect(matrix[2][5]).toBeCloseTo(-Math.sin(0.245));
    expect(matrix[0][6]).toBeCloseTo(-Math.sin(0.5 * 0.7 ** 3));
    expect(matrix[2][2]).toBeCloseTo(Math.cos(0.245));
    expect(matrix[0][4]).toBe(0);
    // Two neurons that differ only in dimension 7 are drawn apart.
    const sizes = [2, 2, 2, 2, 2, 2, 2, 2];
    const a = project(matrix, sizes, [0, 0, 0, 0, 0, 0, 0, 0]);
    const b = project(matrix, sizes, [0, 0, 0, 0, 0, 0, 0, 1]);
    expect(a).not.toEqual(b);
    // At angle 0 they fall on each other.
    const flat = projectionMatrix(8, 0);
    expect(project(flat, sizes, [1, 0, 1, 0, 0, 0, 0, 0])).toEqual(
      project(flat, sizes, [1, 0, 1, 1, 1, 1, 1, 1]),
    );
  });

  it('filters by slice', () => {
    expect(isOnSlice([1, 2, 3, 4, 0], [null, null, null, 4, null])).toBe(true);
    expect(isOnSlice([1, 2, 3, 3, 0], [null, null, null, 4, null])).toBe(false);
  });
});
