import { describe, expect, it } from 'vitest';
import { CATALOGUE, type Case } from '../catalogue';
import {
  CELL_COUNT,
  type CellState,
  cellMark,
  columnOf,
  type GroupRow,
  type Mark,
  rowsOf,
  sectionOf,
  type TestRow,
  TIERS,
  unplaced,
} from '../matrixLayout';

const byName = (name: string): Case => {
  const found = CATALOGUE.find(test => test.name === name);
  if (!found) throw new Error(`no test ${name}`);
  return found;
};

const rows = rowsOf(CATALOGUE);
const testRows = rows.filter((row): row is TestRow => row.kind === 'test');
const groupRows = rows.filter((row): row is GroupRow => row.kind === 'group');

/** What a test's cell in `column` and `tier` must show, from the catalogue's fields alone. */
function expected(test: Case, column: string, tier: Case['tiers'][number]): CellState {
  if (column !== columnOf(test)) return 'blank';
  if (!test.tiers.includes(tier)) return 'gap';
  if (test.ignored !== undefined) return 'bug';
  return test.tierUnchecked?.includes(tier) ? 'unchecked' : 'checked';
}

describe('the matrix', () => {
  it('puts every test of the catalogue in a row of its own that holds it', () => {
    expect(unplaced(CATALOGUE)).toEqual([]);
  });

  it('loses a test that runs ticks but names no tier, so the check above can fail', () => {
    const lost: Case = { ...byName('processing_in_place_counts_runs_across_tiers'), tiers: [] };
    expect(unplaced([lost])).toEqual([lost.name]);
  });

  it('gives every case exactly one test row', () => {
    const names = testRows.map(row => row.test.name);
    expect(names.sort()).toEqual(CATALOGUE.map(test => test.name).sort());
  });

  it("draws a test row's cells from its tiers, tierUnchecked and ignored", () => {
    for (const row of testRows) {
      for (const cell of row.cells) {
        const want = expected(row.test, cell.column, cell.tier);
        expect(cell.state, `${row.test.name} ${cell.column} ${cell.tier}`).toBe(want);
        const holds = want !== 'gap' && want !== 'blank';
        expect(cell.tests, row.test.name).toEqual(holds ? [row.test] : []);
      }
    }
  });

  it('marks a tier that runs unasserted, and a known bug, in the test row', () => {
    const test = byName('processing_in_place_counts_runs_across_tiers');
    const unchecked: Case = { ...test, tierUnchecked: ['ram'] };
    const [, row] = rowsOf([unchecked]) as [GroupRow, TestRow];
    const states = row.cells.filter(cell => cell.column === 'one').map(cell => cell.state);
    expect(states).toEqual(['checked', 'unchecked', 'checked']);
    const bug: Case = { ...test, tiers: ['gpu'], ignored: 'bug: x' };
    const [, bugRow] = rowsOf([bug]) as [GroupRow, TestRow];
    const bugStates = bugRow.cells.filter(cell => cell.column === 'one').map(cell => cell.state);
    expect(bugStates).toEqual(['bug', 'gap', 'gap']);
  });

  it('heads each group of a section with a row that sums up its test rows', () => {
    for (const group of groupRows) {
      const own = testRows.filter(
        row => row.group === group.group && row.section === group.section,
      );
      expect(
        own.map(row => row.test),
        group.key,
      ).toEqual(group.tests);
      // Its test rows come right after it.
      const at = rows.indexOf(group);
      expect(rows.slice(at + 1, at + 1 + own.length), group.key).toEqual(own);
      for (const cell of group.cells) {
        const held = own.flatMap(row =>
          row.cells.filter(
            other =>
              other.column === cell.column && other.tier === cell.tier && other.tests.length > 0,
          ),
        );
        const marks = held.map(other => other.state as Mark);
        expect(cell.state, `${group.key} ${cell.column} ${cell.tier}`).toBe(
          cellMark(marks) ?? 'gap',
        );
        expect(cell.tests, group.key).toEqual(held.flatMap(other => other.tests));
      }
    }
  });

  it('gives a row of runs every cell, one of creating a file the one-process ones, and none to the rest', () => {
    for (const row of rows) {
      const want = { run: CELL_COUNT, create: TIERS.length, untiered: 0 }[row.section];
      expect(row.cells, row.key).toHaveLength(want);
      if (row.section === 'create') {
        for (const cell of row.cells) expect(cell.column, row.key).toBe('one');
      }
      if (row.kind === 'test') expect(row.section, row.key).toBe(sectionOf(row.test));
    }
  });
});
