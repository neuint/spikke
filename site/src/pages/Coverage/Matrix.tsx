import { Fragment, useState } from 'react';
import { Button } from '../../ds';
import type { Case, Tier } from './catalogue';
import {
  CELL_COUNT,
  type Cell,
  type CellState,
  COLUMNS,
  type GroupRow,
  type Mark,
  markOf,
  type Row,
  rowsOf,
  type Section,
  type TestRow,
  TIERS,
} from './matrixLayout';

// The matrix, drawn from its layout (matrixLayout.ts). A group's heading row sums up its tests,
// and under it each test has a row of its own, whose name links to its card: its cells are those
// of its own column, each covered (with its mark) or a gap. A group's test rows can be folded
// away; all are shown at first.

const SYMBOL: Record<Mark, string> = { checked: '✓', unchecked: '?', bug: '✗' };

const MEANS: Record<Mark, string> = {
  checked: 'runs here and asserts the tier',
  unchecked: 'runs here, tier not asserted',
  bug: 'known bug: ignored',
};

/** The text of the line before the first row of a section, where the section changes. */
const BREAK: Partial<Record<Section, string>> = {
  create:
    'Creating a file: planned in a tier and done by one process, so its rows have tier cells under one process only.',
  untiered: 'No tier: refused before anything runs, or not the binary.',
};

function cellClass(state: CellState, tier: Tier): string {
  return `cell ${state}${tier === 'gpu' ? ' first' : ''}`;
}

/** A cell of a group's heading row: how many of its tests hold it, in the colour of the best. */
function GroupCell({ cell }: { cell: Cell }) {
  const { state, tests, tier } = cell;
  const title =
    state === 'gap'
      ? `gap: no test of the group runs here in ${tier}`
      : `${tests.length} test(s) of the group run here in ${tier}`;
  return (
    <td className={cellClass(state, tier)} title={title}>
      {state !== 'gap' && state !== 'blank' && (
        <span className={`chip ${state}`}>{tests.length}</span>
      )}
    </td>
  );
}

/** A cell of a test's row: its mark, a gap in its own column, or blank in another. */
function TestCell({ cell, name }: { cell: Cell; name: string }) {
  const { state, tier } = cell;
  const title =
    state === 'gap'
      ? `gap: ${name} doesn't run in ${tier}`
      : state === 'blank'
        ? undefined
        : `${name}: ${MEANS[state]} (${tier})`;
  return (
    <td className={cellClass(state, tier)} title={title}>
      {state !== 'gap' && state !== 'blank' && (
        <span className={`chip ${state}`} role="img" aria-label={MEANS[state]}>
          {SYMBOL[state]}
        </span>
      )}
    </td>
  );
}

/** The blank cells after the one-process cells of a row of creating a file. */
function Rest({ row }: { row: Row }) {
  if (row.section !== 'create') return null;
  return <td colSpan={CELL_COUNT - row.cells.length} className="cell blank first" />;
}

function GroupLine({
  row,
  open,
  onToggle,
}: {
  row: GroupRow;
  open: boolean;
  onToggle: () => void;
}) {
  return (
    <tr className="matrix-group">
      <th className="matrix-row" scope="rowgroup">
        <span className="matrix-group-head">
          <Button
            size="small"
            variant="bordered"
            type="secondary"
            aria-expanded={open}
            aria-label={`${open ? 'Fold' : 'Show'} the tests of ${row.label}`}
            onClick={onToggle}>
            {open ? '−' : '+'}
          </Button>
          {row.label}
        </span>
      </th>
      {row.section === 'untiered' ? (
        <td colSpan={CELL_COUNT} className="cell blank first" />
      ) : (
        row.cells.map(cell => <GroupCell key={`${cell.column} ${cell.tier}`} cell={cell} />)
      )}
      <Rest row={row} />
      <td className="matrix-count">{row.tests.length}</td>
    </tr>
  );
}

function TestLine({ row, number }: { row: TestRow; number: number }) {
  const { test } = row;
  const mark = markOf(test);
  return (
    <tr className="matrix-test">
      <th className="matrix-row" scope="row">
        <a href={`#${test.name}`} title={test.name}>
          <span className="case-number">#{number}</span> <code>{test.name}</code>
        </a>
      </th>
      {row.section === 'untiered' ? (
        <td colSpan={CELL_COUNT} className={`cell ${mark} first`}>
          <span className={`chip ${mark}`} role="img" aria-label={MEANS[mark]}>
            {SYMBOL[mark]}
          </span>{' '}
          {test.mode === 'helper' ? 'a test of the test harness' : 'refused: runs in no tier'}
        </td>
      ) : (
        row.cells.map(cell => (
          <TestCell key={`${cell.column} ${cell.tier}`} cell={cell} name={test.name} />
        ))
      )}
      <Rest row={row} />
      <td className="matrix-count" />
    </tr>
  );
}

export function Matrix({ catalogue }: { catalogue: Case[] }) {
  const number = new Map(catalogue.map((test, index) => [test.name, index + 1]));
  const rows = rowsOf(catalogue);
  // The heading rows whose tests are folded away, by key: none at first.
  const [folded, setFolded] = useState<Set<string>>(() => new Set());
  const toggle = (key: string) =>
    setFolded(previous => {
      const next = new Set(previous);
      if (!next.delete(key)) next.add(key);
      return next;
    });
  const groupKey = (row: Row) => `${row.section} ${row.group}`;
  return (
    <div className="scroll">
      <table className="matrix">
        <colgroup>
          <col className="matrix-row-col" />
          {Array.from({ length: CELL_COUNT }, (_, index) => (
            <col key={index} />
          ))}
          <col className="matrix-count-col" />
        </colgroup>
        <thead>
          <tr>
            <th rowSpan={2} className="matrix-row">
              group, then each test
            </th>
            {COLUMNS.map(column => (
              <th key={column.key} colSpan={TIERS.length} className="matrix-mode">
                {column.label}
              </th>
            ))}
            <th rowSpan={2}>tests</th>
          </tr>
          <tr>
            {COLUMNS.map(column => (
              <Fragment key={column.key}>
                {TIERS.map(tier => (
                  <th key={tier} className={tier === 'gpu' ? 'matrix-tier first' : 'matrix-tier'}>
                    {tier}
                  </th>
                ))}
              </Fragment>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((row, index) => (
            <Fragment key={row.key}>
              {BREAK[row.section] && rows[index - 1]?.section !== row.section && (
                <tr className="matrix-break">
                  <td colSpan={CELL_COUNT + 2}>{BREAK[row.section]}</td>
                </tr>
              )}
              {row.kind === 'group' ? (
                <GroupLine row={row} open={!folded.has(row.key)} onToggle={() => toggle(row.key)} />
              ) : (
                !folded.has(groupKey(row)) && (
                  <TestLine row={row} number={number.get(row.test.name) ?? 0} />
                )
              )}
            </Fragment>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** What the marks of the matrix mean. */
export function MatrixLegend() {
  return (
    <div className="matrix-legend">
      <span>
        <span className="chip checked">{SYMBOL.checked}</span> the test runs there and asserts the{' '}
        <code>tier: X</code> line
      </span>
      <span>
        <span className="chip unchecked">{SYMBOL.unchecked}</span> runs there under the default
        plan, tier not asserted
      </span>
      <span>
        <span className="chip bug">{SYMBOL.bug}</span> known bug: the test is ignored, it covers
        nothing yet
      </span>
      <span>
        <span className="chip checked">3</span> in a group's row: how many of its tests run there,
        in the colour of the best mark
      </span>
      <span>
        <span className="swatch gap" /> gap: the test doesn't run there (in a group's row: none of
        its tests)
      </span>
      <span>
        <span className="swatch blank" /> not the test's column, or creating a file (one process
        only)
      </span>
    </div>
  );
}
