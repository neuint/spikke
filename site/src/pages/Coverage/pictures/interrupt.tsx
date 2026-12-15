import type { InterruptDetail, InterruptOutcome, InterruptStop } from '../catalogue';
import type { Phase } from './animate';
import { Caption, type Drawn, plural, span } from './parts';

// A Ctrl-C on the timeline of chunk steps, one row a tier: where it comes, what the run does after
// it (finish the tick and write, or quit at once), and the status flag of the file from the first
// write to what the test finds.

const TOP = 34;
const ROW = 92;
const TRACK_X = 170;
const TRACK_W = 700;

interface Segment {
  label: string;
  from: number;
  steps: number;
  write: boolean;
}

/** The chunk steps of a run in one tier: a pass a tick (or the creation), then the write. */
function segmentsOf(detail: InterruptDetail, stop: InterruptStop): Segment[] {
  const segments: Segment[] = [];
  let from = 0;
  const passes = Math.max(1, detail.ticks);
  for (let pass = 0; pass < passes; pass++) {
    segments.push({
      label: detail.ticks === 0 ? 'create' : `tick ${pass + 1}`,
      from,
      steps: stop.chunks,
      write: stop.tier === 'file',
    });
    from += stop.chunks;
  }
  if (stop.tier !== 'file') {
    segments.push({ label: 'write', from, steps: stop.chunks, write: true });
  }
  return segments;
}

const FINAL: Record<InterruptOutcome, (tick: number) => { text: string; bad: boolean }> = {
  removed: () => ({ text: 'removed: the half-written file is gone', bad: true }),
  'not created': () => ({ text: 'no file: nothing was written', bad: false }),
  complete: () => ({ text: 'complete (0): every byte was written', bad: false }),
  'ends at a tick': tick => ({ text: `complete (0) at tick ${tick}`, bad: false }),
  corrupted: () => ({ text: 'being written (1): reported corrupted', bad: true }),
  unchanged: () => ({ text: 'complete (0): byte for byte as it was', bad: false }),
};

export function interruptPicture(detail: InterruptDetail): Drawn {
  const creating = detail.target === 'new file';
  const press = detail.presses === 2 ? 'two Ctrl-Cs' : 'a Ctrl-C';
  const phases: Phase[] = [
    {
      label: 'plan',
      note: `${creating ? 'A new file is created' : detail.target === 'shards together' ? `The parts run ${plural(detail.ticks, 'tick')} together` : `A file runs ${plural(detail.ticks, 'tick')} in place`}. The gpu and ram tiers count a step for each chunk processed and, at the end, one for each chunk written; the file tier writes a chunk in the step that processes it.`,
      seconds: 2.4,
    },
    {
      label: 'run',
      note: `The run goes through its chunk steps until ${press} after step ${detail.stops.map(stop => `${stop.step} (${stop.tier})`).join(', ')}.`,
      seconds: 3,
    },
    {
      label: detail.presses === 2 ? 'quit' : 'stop',
      note:
        detail.presses === 2
          ? 'The second Ctrl-C quits at once (status 130): the run reports the file as its status flag says it is, or removes a new one.'
          : creating
            ? 'The first Ctrl-C is acknowledged at once ("stopping after the current step"), and the run ends after that step.'
            : 'The first Ctrl-C never stops a tick: the run finishes the tick it came in, writes what it reached, and stops.',
      seconds: 3,
    },
    {
      label: 'checked',
      note: detail.outcome
        ? 'What the test finds of the file, and the rest of what it asserts in the list below.'
        : 'The test checks what the run prints, in the list below.',
      seconds: 3.2,
    },
  ];
  const height = TOP + detail.stops.length * ROW + 4;

  return {
    phases,
    height,
    label: `${press} on the chunk steps of the ${detail.stops.map(stop => stop.tier).join(', ')} tiers`,
    draw: frame => (
      <>
        <Caption>
          {`${detail.target}${detail.ticks > 0 ? ` · ${plural(detail.ticks, 'tick')}` : ''} · ${press}`}
        </Caption>
        {detail.stops.map((stop, row) => {
          const y0 = TOP + row * ROW;
          const segments = segmentsOf(detail, stop);
          const total = segments.reduce((sum, segment) => sum + segment.steps, 0);
          const x = (step: number) => TRACK_X + (TRACK_W * Math.min(step, total)) / total;
          const step = Math.min(stop.step, total);
          // Where the run ends: at once, at the end of the tick, and the write after it.
          const ticksEnd = detail.ticks * stop.chunks;
          // A first Ctrl-C in the ticks of a run lets the tick end; one in the write stops it there.
          const inPlace = !creating && detail.presses === 1 && step < total && step <= ticksEnd;
          const tickEnd = inPlace
            ? Math.min(ticksEnd, Math.ceil(step / stop.chunks) * stop.chunks)
            : step;
          const writes = inPlace && stop.tier !== 'file';
          const stoppedTick = Math.max(1, Math.ceil(step / stop.chunks));
          let reached = 0;
          let written = 0;
          if (frame.phase === 1) reached = step * span(frame.share, 0, 0.95);
          if (frame.phase >= 2) {
            const share = frame.phase === 2 ? frame.share : 1;
            reached = step + (tickEnd - step) * span(share, 0, 0.45);
            written = writes ? stop.chunks * span(share, 0.5, 0.95) : 0;
          }
          const firstWrite = stop.tier === 'file' ? 0 : total - stop.chunks;
          const writing = creating
            ? reached > firstWrite + 1e-9 || (stop.tier === 'file' && reached > 0)
            : stop.tier === 'file'
              ? frame.phase >= 1
              : reached > firstWrite + 1e-9 || written > 0;
          let status = creating ? 'no file yet' : 'complete (0)';
          let bad = false;
          if (writing) {
            status = 'being written (1)';
            bad = true;
          }
          if (frame.phase === 3 || (frame.phase === 2 && frame.share > 0.95)) {
            if (detail.outcome) {
              const final = FINAL[detail.outcome](stoppedTick);
              status = final.text;
              bad = final.bad;
            } else {
              status = 'not asserted (the test checks the messages)';
              bad = false;
            }
          }
          return (
            <g key={stop.tier}>
              <text className="t-title" x={14} y={y0 + 24}>
                tier: {stop.tier}
              </text>
              <text className="t-soft" x={14} y={y0 + 42}>
                {plural(stop.chunks, 'chunk')} a pass
              </text>
              <text className="t-soft" x={14} y={y0 + 58}>
                {plural(total, 'step')} in all
              </text>
              <rect className="track" x={TRACK_X} y={y0 + 10} width={TRACK_W} height={22} />
              {segments.map(segment => (
                <g key={segment.label}>
                  <line
                    className="tick"
                    x1={x(segment.from)}
                    y1={y0 + 6}
                    x2={x(segment.from)}
                    y2={y0 + 36}
                  />
                  {(TRACK_W * segment.steps) / total > 44 && (
                    <text className="t-soft" x={x(segment.from) + 4} y={y0 + 48}>
                      {segment.label}
                    </text>
                  )}
                </g>
              ))}
              <rect
                className="bar-run"
                x={TRACK_X}
                y={y0 + 12}
                width={x(reached) - TRACK_X}
                height={18}
              />
              {written > 0 && (
                <rect
                  className="bar-stop"
                  x={x(total - stop.chunks)}
                  y={y0 + 12}
                  width={x(total - stop.chunks + written) - x(total - stop.chunks)}
                  height={18}
                />
              )}
              {frame.phase >= 1 && (frame.phase > 1 || frame.share > 0.95) && (
                <g>
                  <line className="cv-ctrlc" x1={x(step)} y1={y0 + 2} x2={x(step)} y2={y0 + 40} />
                  <text
                    className="t-mid cv-warn"
                    x={Math.min(x(step), TRACK_X + TRACK_W - 50)}
                    y={y0 + 62}>
                    {detail.presses === 2 ? 'Ctrl-C ×2' : 'Ctrl-C'} after step {stop.step}
                  </text>
                </g>
              )}
              <text className={bad ? 't-bad' : 'cv-ok'} x={TRACK_X} y={y0 + 80}>
                status: {status}
              </text>
            </g>
          );
        })}
      </>
    ),
  };
}
