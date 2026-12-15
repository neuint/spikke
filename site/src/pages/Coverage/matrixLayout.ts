import type { Case, Tier } from './catalogue';

// The layout of the coverage matrix, without React: which rows it has and what each cell shows. A
// column is a way of running (one process, shards together, processes, replicas that vote) in a
// tier. Every group of tests has a heading row, whose cells sum up its tests, and under it a row
// for each of its tests, whose cells are those of the test's own column: covered there (its tier
// asserted or not, or a known bug) or a gap. The tests that run ticks have every column. Creating
// a file is planned in a tier and done by one process, so its rows have only the one-process
// tier cells. Refusals and the test helper have no tier: their rows have no tier cell.

export type Column = 'one' | 'shards' | 'processes' | 'voting';

export const COLUMNS: { key: Column; label: string }[] = [
  { key: 'one', label: 'one process' },
  { key: 'shards', label: 'shards together' },
  { key: 'processes', label: 'processes' },
  { key: 'voting', label: 'replicas (voting)' },
];

export const TIERS: Tier[] = ['gpu', 'ram', 'file'];

/** The tier cells of a row that has every column. */
export const CELL_COUNT = COLUMNS.length * TIERS.length;

/** The column of a test, or null for one that runs in no tier. */
export function columnOf(test: Case): Column | null {
  switch (test.mode) {
    case 'create':
    case 'one file':
      return 'one';
    case 'monitor':
      return test.detail.kind === 'monitor' && test.detail.run === 'replicas' ? 'processes' : 'one';
    case 'shards together':
      return 'shards';
    case 'processes':
      return 'processes';
    case 'replicas':
      return test.voting ? 'voting' : 'processes';
    case 'refusal':
    case 'helper':
      return null;
  }
}

export type Mark = 'checked' | 'unchecked' | 'bug';

/** How a test holds a cell: asserting its tier, running there unasserted, or as a known bug. */
export function markOf(test: Case, tier?: Tier): Mark {
  if (test.ignored !== undefined) return 'bug';
  if (tier && test.tierUnchecked?.includes(tier)) return 'unchecked';
  return 'checked';
}

/** The state a heading cell shows: the best of its tests' marks, or null for a gap. */
export function cellMark(marks: Mark[]): Mark | null {
  if (marks.includes('checked')) return 'checked';
  if (marks.includes('unchecked')) return 'unchecked';
  if (marks.includes('bug')) return 'bug';
  return null;
}

/**
 * What a cell shows: a mark; `gap`, a tier cell no test of the row holds (of a test row: in the
 * test's own column); or `blank`, a column a test row isn't in.
 */
export type CellState = Mark | 'gap' | 'blank';

export interface Cell {
  column: Column;
  tier: Tier;
  /** The tests of the row that hold the cell. */
  tests: Case[];
  state: CellState;
}

/**
 * `run`: every column's tier cells. `create`: the one-process tier cells only. `untiered`: no
 * tier cell.
 */
export type Section = 'run' | 'create' | 'untiered';

interface RowBase {
  key: string;
  section: Section;
  /** The group the row belongs to. */
  group: string;
  cells: Cell[];
}

/** The heading row of a group in a section: its cells sum up the group's tests there. */
export interface GroupRow extends RowBase {
  kind: 'group';
  label: string;
  tests: Case[];
}

/** One test, in the section its mode puts it in. */
export interface TestRow extends RowBase {
  kind: 'test';
  test: Case;
}

export type Row = GroupRow | TestRow;

const NO_TICK: Case['mode'][] = ['create', 'refusal', 'helper'];
const NO_TIER: Case['mode'][] = ['refusal', 'helper'];

const COLUMNS_OF: Record<Section, Column[]> = {
  run: COLUMNS.map(column => column.key),
  create: ['one'],
  untiered: [],
};

/** The section a test's row is in. */
export function sectionOf(test: Case): Section {
  if (NO_TIER.includes(test.mode)) return 'untiered';
  return NO_TICK.includes(test.mode) ? 'create' : 'run';
}

function testCells(test: Case, columns: Column[]): Cell[] {
  const own = columnOf(test);
  const cells: Cell[] = [];
  for (const column of columns) {
    for (const tier of TIERS) {
      const holds = column === own && test.tiers.includes(tier);
      cells.push({
        column,
        tier,
        tests: holds ? [test] : [],
        state: holds ? markOf(test, tier) : column === own ? 'gap' : 'blank',
      });
    }
  }
  return cells;
}

function groupCells(tests: TestRow[], columns: Column[]): Cell[] {
  const cells: Cell[] = [];
  for (const column of columns) {
    for (const tier of TIERS) {
      const held = tests.flatMap(row =>
        row.cells.filter(cell => cell.column === column && cell.tier === tier && cell.tests.length),
      );
      const mark = cellMark(held.map(cell => cell.state as Mark));
      cells.push({
        column,
        tier,
        tests: held.flatMap(cell => cell.tests),
        state: mark ?? 'gap',
      });
    }
  }
  return cells;
}

/**
 * The rows of the matrix: the groups that run ticks, then creating a file, then no tier; in each,
 * a group's heading row and then a row for each of its tests, in the catalogue's order.
 */
export function rowsOf(catalogue: Case[]): Row[] {
  const groups: string[] = [];
  for (const test of catalogue) if (!groups.includes(test.group)) groups.push(test.group);
  const rows: Row[] = [];
  for (const section of ['run', 'create', 'untiered'] as Section[]) {
    const columns = COLUMNS_OF[section];
    for (const group of groups) {
      const tests = catalogue.filter(test => test.group === group && sectionOf(test) === section);
      if (tests.length === 0) continue;
      const testRows: TestRow[] = tests.map(test => ({
        kind: 'test',
        key: `test ${test.name}`,
        section,
        group,
        test,
        cells: testCells(test, columns),
      }));
      const label = section === 'create' ? `${group}: creating a file` : group;
      rows.push({
        kind: 'group',
        key: `${section} ${group}`,
        section,
        group,
        label,
        tests,
        cells: groupCells(testRows, columns),
      });
      rows.push(...testRows);
    }
  }
  return rows;
}

/**
 * The names of the tests the matrix would lose: those without a row of their own, and those in
 * a section with tiers that hold none of its cells.
 */
export function unplaced(catalogue: Case[]): string[] {
  const placed = new Set<string>();
  for (const row of rowsOf(catalogue)) {
    if (row.kind !== 'test') continue;
    if (row.section === 'untiered' || row.cells.some(cell => cell.tests.length > 0)) {
      placed.add(row.test.name);
    }
  }
  return catalogue.filter(test => !placed.has(test.name)).map(test => test.name);
}
