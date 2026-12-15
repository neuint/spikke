import { num } from '../../../model/sizes';
import { shardRange } from '../../../model/space';
import type { ShardsDetail } from '../catalogue';
import type { Phase } from './animate';
import {
  at,
  Box,
  Caption,
  cycleShare,
  type Drawn,
  Mark,
  mix,
  Packet,
  plural,
  spaceOf,
  span,
  tickOf,
} from './parts';

// A network cut into parts. Run together, every part runs the tick, sends what goes to another
// part to its outbox, and at the barrier `route` sums it per node and `deliver` adds it to the
// part's next inbox. Run alone, a part drops what it sends, and falls out of step.

const CELLS = 8;
const CYCLES = 3;
const PART_Y = 64;
const PART_H = 64;
const ROUTE: [number, number] = [450, 196];

export function shardsPicture(detail: ShardsDetail): Drawn {
  const space = spaceOf(detail.space);
  const total = space?.total ?? 0n;
  const width = (900 - 40) / detail.parts;
  const partX = (k: number) => 20 + k * width + 8;
  const partW = width - 16;
  const cycles = Math.min(CYCLES, Math.max(1, detail.ticks));
  const runs = (k: number) => detail.runs?.includes(k) ?? true;
  const ranges = Array.from({ length: detail.parts }, (_, k) => shardRange(total, k, detail.parts));
  const phases: Phase[] = [
    {
      label: 'cut',
      note: `The ${detail.space} space (${num(total)} nodes) is cut into ${detail.parts} parts: ${ranges.map(([a, b]) => `${num(a)}..${num(b)}`).join(', ')}, each a file of its own.`,
      seconds: 2.4,
    },
    {
      label: plural(detail.ticks, 'tick'),
      note: detail.together
        ? 'Each part runs the tick and puts what its edges send to the other parts in its outbox. At the barrier route sums it per node and channel, in a fixed order, and deliver adds it to each part’s next inbox; only then does any part end the tick.'
        : `${detail.runs ? `Part ${detail.runs.join(', ')} runs` : 'Each part runs'} in a run of its own: what its edges send to another part has nowhere to go and is dropped.`,
      seconds: 2.8 * cycles,
    },
    { label: 'checked', note: 'What the test asserts, in the list below.', seconds: 3.2 },
  ];

  return {
    phases,
    height: 250,
    label: `${detail.parts} parts of a ${detail.space} network ${detail.together ? 'run together' : 'run alone'}`,
    draw: frame => {
      const cutting = frame.phase === 0 ? span(frame.share, 0.15, 0.85) : 1;
      const inTicks = frame.phase === 1;
      const local = inTicks ? cycleShare(frame.share, cycles) : 0;
      const tick = tickOf(frame, 1, detail.ticks);
      const computing = inTicks && local < 0.3;
      const sending = inTicks && local >= 0.3 && local < 0.55;
      const delivering = inTicks && local >= 0.55 && local < 0.85;
      const barrier = inTicks && local >= 0.85;
      return (
        <>
          <Caption>
            {`${detail.space} · ${plural(detail.edges, 'edge')} per node · ${detail.parts} parts · ${plural(detail.ticks, 'tick')} · ${detail.together ? 'run together' : 'run alone'}${tick > 0 ? ` · tick ${tick}` : ''}`}
          </Caption>
          {ranges.map(([first, end], k) => {
            const whole = 20 + (860 * k) / detail.parts;
            const x = mix(whole, partX(k), cutting);
            const w = mix(860 / detail.parts, partW, cutting);
            const on = runs(k);
            return (
              <g key={k} opacity={on ? 1 : 0.45}>
                <rect
                  className={on ? 'panel' : 'wait'}
                  x={x}
                  y={PART_Y - 26}
                  width={w}
                  height={PART_H + 30}
                  rx={4}
                />
                <text className="t-title" x={x + 10} y={PART_Y - 8}>
                  part {k} · nodes {num(first)}..{num(end)}
                </text>
                {Array.from({ length: CELLS }, (_, cell) => (
                  <rect
                    key={cell}
                    className={computing && on ? 'warm' : tick > 0 && on ? 'acc' : 'box'}
                    x={x + 10 + (cell * (w - 20)) / CELLS}
                    y={PART_Y + 6}
                    width={(w - 20) / CELLS - 4}
                    height={22}
                    rx={2}
                  />
                ))}
                <text className="t-soft" x={x + 10} y={PART_Y + 52}>
                  {on ? `outbox → ${detail.together ? 'route' : 'nowhere'}` : 'not run'}
                </text>
              </g>
            );
          })}
          <Box
            x={ROUTE[0] - 130}
            y={ROUTE[1] - 4}
            w={260}
            h={40}
            className={detail.together ? (delivering ? 'vio' : 'box') : 'wait'}
            title={detail.together ? 'barrier: route, deliver' : 'no other part: dropped'}
          />
          {ranges.map((_, k) => {
            if (!runs(k)) return null;
            const from: [number, number] = [partX(k) + partW / 2, PART_Y + PART_H];
            const to: [number, number] = [ROUTE[0], ROUTE[1]];
            if (sending) {
              return <Packet key={k} point={at([from, to], span((local - 0.3) / 0.25, 0, 1))} />;
            }
            if (delivering && detail.together) {
              return (
                <Packet
                  key={k}
                  className="vio"
                  point={at([to, from], span((local - 0.55) / 0.3, 0, 1))}
                />
              );
            }
            if (delivering) {
              return (
                <text key={k} className="t-bad t-mid" x={ROUTE[0]} y={ROUTE[1] - 12}>
                  ✗ lost
                </text>
              );
            }
            return null;
          })}
          {barrier && detail.together && (
            <g>
              <line
                className="barrier"
                x1={20}
                y1={PART_Y + PART_H + 10}
                x2={880}
                y2={PART_Y + PART_H + 10}
              />
              <text className="t-vio" x={24} y={PART_Y + PART_H + 26}>
                barrier: every part has run tick {tick}
              </text>
            </g>
          )}
          {frame.phase === 2 && detail.together && (
            <Mark x={24} y={240} ok>
              the parts put together give the bytes of the whole network
            </Mark>
          )}
        </>
      );
    },
  };
}
