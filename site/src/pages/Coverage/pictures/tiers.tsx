import type { Point } from '../../Guide/labs/svg';
import type { Case, Tier, TiersDetail } from '../catalogue';
import type { Frame, Phase } from './animate';
import {
  at,
  Box,
  Caption,
  cycleShare,
  type Drawn,
  Mark,
  plural,
  spaceLabel,
  span,
  tickOf,
} from './parts';

// Where the records are in each tier, and how chunks go through the GPU: all of them stay on the
// GPU in `gpu`; in `ram` the file is read into RAM and chunks go RAM, GPU, RAM in every tick; in
// `file` chunks go file, GPU, file in every tick and nothing is held in RAM. One row a tier, for
// the tiers the test runs in.

const ROW = 100;
const TOP = 36;
const FILE_X = 150;
const RAM_X = 410;
const GPU_X = 660;
const STORE_W = 220;
const CHUNKS = 4;
const SLOT_W = 36;
const SLOT_GAP = 46;
const CHUNK_H = 18;
/** Tick cycles drawn at most, however many ticks the test runs. */
const CYCLES = 3;

type Place = 'file' | 'ram' | 'gpu';

const STORE_X: Record<Place, number> = { file: FILE_X, ram: RAM_X, gpu: GPU_X };

function slot(place: Place, index: number, y: number, whole: boolean): Point {
  const left = STORE_X[place] + 20;
  if (whole) return [left + (CHUNKS * SLOT_GAP - (SLOT_GAP - SLOT_W)) / 2, y];
  if (place === 'gpu') return [STORE_X.gpu + STORE_W / 2, y];
  return [left + index * SLOT_GAP + SLOT_W / 2, y];
}

interface ChunkAt {
  point: Point;
  className: string;
  hidden?: boolean;
}

/** Where chunk `index` of a row of tier `tier` is, and how it is drawn, at `frame`. */
function chunkAt(
  tier: Tier,
  index: number,
  y: number,
  frame: Frame,
  creating: boolean,
  cycles: number,
): ChunkAt {
  const whole = tier === 'gpu';
  const home: Place = tier === 'ram' ? 'ram' : 'file';
  const move = (from: Place, to: Place, share: number): Point =>
    at([slot(from, index, y, whole), slot(to, index, y, whole)], share);
  const count = whole ? 1 : CHUNKS;
  const { phase, share } = frame;

  if (creating) {
    // Phase 0: made on the GPU one by one and kept (gpu), put in RAM (ram) or written (file).
    if (phase === 0) {
      const from = index / count;
      const to = (index + 1) / count;
      if (share < from)
        return { point: slot('gpu', index, y, whole), className: 'box', hidden: true };
      const local = (share - from) / (to - from);
      if (tier === 'gpu' || local < 0.5)
        return { point: slot('gpu', index, y, whole), className: local < 1 ? 'warm' : 'acc' };
      return { point: move('gpu', home, span(local, 0.5, 1)), className: 'acc' };
    }
    if (phase === 1 && tier !== 'file') {
      const from = tier === 'gpu' ? 'gpu' : 'ram';
      return { point: move(from, 'file', span(share, 0.1, 0.8)), className: 'acc' };
    }
    return { point: slot('file', index, y, whole), className: 'acc' };
  }

  // Phase 0: the file is read: to the GPU (gpu), to RAM (ram), not at all (file).
  if (phase === 0) {
    if (tier === 'file') return { point: slot('file', index, y, whole), className: 'box' };
    return {
      point: move('file', tier, span(share, 0.15 + index * 0.08, 0.6 + index * 0.08)),
      className: 'box',
    };
  }
  if (phase === 1) {
    const inTick = cycleShare(share, cycles);
    if (whole) {
      return { point: slot('gpu', 0, y, true), className: inTick < 0.85 ? 'warm' : 'acc' };
    }
    const from = index / CHUNKS;
    const to = (index + 1) / CHUNKS;
    if (inTick < from) return { point: slot(home, index, y, false), className: 'box' };
    if (inTick >= to) return { point: slot(home, index, y, false), className: 'acc' };
    const local = (inTick - from) / (to - from);
    if (local < 0.35) return { point: move(home, 'gpu', span(local, 0, 0.35)), className: 'box' };
    if (local < 0.65) return { point: slot('gpu', index, y, false), className: 'warm' };
    return { point: move('gpu', home, span(local, 0.65, 1)), className: 'acc' };
  }
  if (phase === 2 && tier !== 'file') {
    return {
      point: move(tier, 'file', span(share, 0.1 + index * 0.06, 0.7 + index * 0.06)),
      className: 'acc',
    };
  }
  return { point: slot('file', index, y, whole), className: 'acc' };
}

export function tiersPicture(test: Case, detail: TiersDetail): Drawn {
  const creating = detail.ticks === 0;
  const tiers = test.tiers.length > 0 ? test.tiers : (['gpu'] as Tier[]);
  const unchecked = new Set(test.tierUnchecked ?? []);
  const cycles = Math.min(CYCLES, Math.max(1, detail.ticks));
  const phases: Phase[] = creating
    ? [
        {
          label: 'create',
          note: `The new records are made on the GPU, a chunk at a time: in gpu one chunk holds them all; in ram the chunks are collected in RAM; in file each is written as soon as it is made.`,
          seconds: 3.6,
        },
        {
          label: 'write',
          note: 'The gpu and ram tiers write the file from what they hold; the file tier has written it already. The status flag says "complete" only after the last sync.',
          seconds: 2,
        },
        { label: 'checked', note: 'What the test asserts, in the list below.', seconds: 3.2 },
      ]
    : [
        {
          label: 'set-up',
          note: 'The plan picks the tier. gpu reads the whole file onto the GPU; ram reads it into RAM; file reads nothing yet and keeps RAM free.',
          seconds: 2.4,
        },
        {
          label: `${plural(detail.ticks, 'tick')}`,
          note: `In each of the ${plural(detail.ticks, 'tick')} every chunk goes through the GPU once: from RAM and back in ram, from the file and back in file; in gpu it never moves.`,
          seconds: 2.6 * cycles,
        },
        {
          label: 'write back',
          note: 'After the last tick gpu and ram write the records back to the file; the file tier wrote every chunk back in each tick.',
          seconds: 2,
        },
        { label: 'checked', note: 'What the test asserts, in the list below.', seconds: 3.2 },
      ];
  const checkedPhase = phases.length - 1;
  const height = TOP + tiers.length * ROW + 8;

  return {
    phases,
    height,
    label: `Chunks of a ${detail.space} space through the GPU in the ${tiers.join(', ')} tier${tiers.length > 1 ? 's' : ''}`,
    draw: frame => (
      <>
        <Caption>
          {`${spaceLabel(detail.space)} · ${plural(detail.edges, 'edge')} per node · ${creating ? 'created' : plural(detail.ticks, 'tick')}`}
        </Caption>
        {tiers.map((tier, row) => {
          const y0 = TOP + row * ROW;
          const chunkY = y0 + 56;
          const count = tier === 'gpu' ? 1 : CHUNKS;
          const tick = creating ? 0 : tickOf(frame, 1, detail.ticks);
          return (
            <g key={tier}>
              <text className="t-title" x={14} y={y0 + 34}>
                tier: {tier}
              </text>
              {frame.phase === checkedPhase ? (
                <Mark x={14} y={y0 + 54} ok={!unchecked.has(tier)}>
                  {unchecked.has(tier) ? 'not asserted' : 'line asserted'}
                </Mark>
              ) : (
                <text className="t-soft" x={14} y={y0 + 54}>
                  {tier === 'gpu'
                    ? 'all on the GPU'
                    : tier === 'ram'
                      ? 'held in RAM'
                      : 'streamed from disk'}
                </text>
              )}
              <Box x={FILE_X} y={y0 + 8} w={STORE_W} h={84} className="panel" />
              <text className="t-soft" x={FILE_X + 10} y={y0 + 26}>
                file
              </text>
              <Box
                x={RAM_X}
                y={y0 + 8}
                w={STORE_W}
                h={84}
                className={tier === 'file' ? 'wait' : 'panel'}
              />
              <text className="t-soft" x={RAM_X + 10} y={y0 + 26}>
                {tier === 'ram' ? 'RAM' : 'RAM: not used'}
              </text>
              <Box x={GPU_X} y={y0 + 8} w={STORE_W} h={84} className="panel" />
              <text className="t-soft" x={GPU_X + 10} y={y0 + 26}>
                GPU{tick > 0 ? ` · tick ${tick} of ${detail.ticks}` : ''}
              </text>
              <line
                className="wire dash"
                x1={FILE_X + STORE_W}
                y1={chunkY}
                x2={RAM_X}
                y2={chunkY}
              />
              <line className="wire dash" x1={RAM_X + STORE_W} y1={chunkY} x2={GPU_X} y2={chunkY} />
              {Array.from({ length: count }, (_, index) => {
                const chunk = chunkAt(tier, index, chunkY, frame, creating, cycles);
                if (chunk.hidden) return null;
                const width = tier === 'gpu' ? CHUNKS * SLOT_GAP - (SLOT_GAP - SLOT_W) : SLOT_W;
                return (
                  <rect
                    key={index}
                    className={chunk.className}
                    x={chunk.point[0] - width / 2}
                    y={chunk.point[1] - CHUNK_H / 2}
                    width={width}
                    height={CHUNK_H}
                    rx={2}
                  />
                );
              })}
              <text className="t-soft" x={14} y={y0 + 72}>
                {tier === 'gpu' ? 'one chunk' : `${count} chunks shown`}
              </text>
            </g>
          );
        })}
      </>
    ),
  };
}
