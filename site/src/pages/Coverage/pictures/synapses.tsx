import { along, type Point } from '../../Guide/labs/svg';
import type { Case, SynapsesDetail } from '../catalogue';
import type { Phase } from './animate';
import {
  bezier,
  bezierPath,
  Caption,
  cycleShare,
  type Drawn,
  mix,
  Packet,
  plural,
  span,
  tickOf,
} from './parts';

// Synapses that change. A row of neurons, each with one synapse drawn as an arc to where it leads:
// a hebb synapse gains weight when its neuron fires, a hop synapse moves, nudge neurons send edits
// that are applied at the barrier (an edit of a synapse that doesn't exist is dropped), and a still
// model changes nothing. Under the row, the edge records a tick changed: only those are written.

const NODES = 8;
/** The tick in which the hop model moves neuron 0's synapse: neuron 1 reads 3 sends, neuron 2 two. */
const MOVE_TICK = 3;
const ROW_Y = 120;
const node = (index: number): Point => [110 + index * 100, ROW_Y];

/** The ends and control point of a synapse's arc from `from` to `to`: above the row, below when it leads back. */
function arcOf(from: number, to: number): [Point, Point, Point] {
  const [x1, y] = node(from);
  const [x2] = node(to);
  const back = to <= from;
  const lift = back ? 70 : 46 + Math.abs(to - from) * 6;
  const y0 = back ? y + 14 : y - 14;
  return [
    [x1, y0],
    [(x1 + x2) / 2, back ? y + lift : y - lift],
    [x2, y0],
  ];
}

export function synapsesPicture(test: Case, detail: SynapsesDetail): Drawn {
  const cycles = Math.min(3, Math.max(1, detail.ticks));
  const split = test.mode === 'shards together' || detail.space.includes('shard');
  const alone = detail.space.includes('shard');
  const changeNote: Record<SynapsesDetail['change'], string> = {
    none: `The ${detail.model} model changes no synapse, so no edge record is written.`,
    'own info': `A synapse of a neuron that fires gains weight (its own info); the records it changed are marked and only they are written.`,
    moves: `Neuron 0's synapse moves to another neuron: it sends to where it led when the tick began and leads to the new place from the next tick. Only its record is written.`,
    'edited by neurons': `Neurons ask for edits of synapses (change); the GPU leaves them in the edit outbox and the host applies them at the barrier, by synapse, then by the neuron that asked. An edit of a synapse that does not exist is dropped and counted.`,
  };
  const phases: Phase[] = [
    {
      label: 'set-up',
      note: `create makes ${detail.model} records: ${detail.space}, ${plural(detail.edges, 'edge')} a node${split ? `, cut into two shards${alone ? ', of which one runs alone' : ' run together'}` : ''}.`,
      seconds: 2,
    },
    {
      label: plural(detail.ticks, 'tick'),
      note: `${changeNote[detail.change]} ${detail.sends ? 'Signals go along the synapses.' : 'Its synapses send nothing.'}`,
      seconds: 3 * cycles,
    },
    { label: 'checked', note: 'What the test asserts, in the list below.', seconds: 3.2 },
  ];

  return {
    phases,
    height: 270,
    label: `Synapses of the ${detail.model} model over ${detail.ticks} ticks`,
    draw: frame => {
      const inTicks = frame.phase === 1;
      const tick = tickOf(frame, 1, detail.ticks);
      const local = inTicks ? cycleShare(frame.share, cycles) : frame.phase > 1 ? 1 : 0;
      const applied = local >= 0.75;
      // Where each synapse leads, and which records this tick changed.
      const destination = (index: number) => {
        if (
          detail.change === 'moves' &&
          index === 0 &&
          (tick > MOVE_TICK || (tick === MOVE_TICK && applied))
        ) {
          return 2;
        }
        return (index + 1) % NODES;
      };
      const firing = (index: number) =>
        detail.change === 'own info' && tick > 0 && index % 2 === tick % 2;
      const edited = new Set<number>(
        detail.change === 'edited by neurons' && tick > 0 ? [1, 6] : [],
      );
      const changed = (index: number) => {
        if (tick === 0) return false;
        if (detail.change === 'own info') return firing(index);
        if (detail.change === 'moves') return index === 0 && tick === MOVE_TICK;
        if (detail.change === 'edited by neurons') return !alone || index < NODES / 2;
        return false;
      };
      const weight = (index: number) =>
        detail.change === 'own info'
          ? 1.4 + Math.min(3, Math.floor((tick + (index % 2 === 0 ? 1 : 0)) / 2))
          : 1.4;
      const shown = (index: number) => !alone || index < NODES / 2;
      const writtenCount = Array.from({ length: NODES }, (_, index) => index).filter(
        index => changed(index) && shown(index) && (applied || frame.phase > 1),
      ).length;
      return (
        <>
          <Caption>
            {`${detail.model} · ${detail.space} · ${plural(detail.edges, 'edge')} per node · ${plural(detail.ticks, 'tick')}${tick > 0 ? ` · tick ${tick}` : ''}`}
          </Caption>
          {split && (
            <g>
              <line className="barrier" x1={460} y1={36} x2={460} y2={200} />
              <text className="t-vio" x={60} y={44}>
                shard 0
              </text>
              <text className="t-vio" x={480} y={44}>
                shard 1{alone ? ': not in this run' : ''}
              </text>
            </g>
          )}
          {Array.from({ length: NODES }, (_, index) => {
            const to = destination(index);
            const on = shown(index);
            return (
              <g key={index} opacity={on ? 1 : 0.3}>
                <path
                  d={bezierPath(...arcOf(index, to))}
                  className={edited.has(index) && applied ? 'wire cv-edited' : 'wire'}
                  style={{ strokeWidth: weight(index) }}
                />
                {detail.sends && inTicks && on && local < 0.5 && (
                  <Packet
                    size={9}
                    point={along(bezier(...arcOf(index, destination(index))), span(local, 0, 0.5))}
                  />
                )}
              </g>
            );
          })}
          {Array.from({ length: NODES }, (_, index) => {
            const [x, y] = node(index);
            return (
              <g key={index} opacity={shown(index) ? 1 : 0.3}>
                <circle
                  className={firing(index) && local < 0.5 ? 'n-fire' : 'n-ring'}
                  cx={x}
                  cy={y}
                  r={13}
                />
                <text className="t-mid" x={x} y={y + 4}>
                  {index}
                </text>
              </g>
            );
          })}
          {detail.change === 'edited by neurons' && inTicks && local >= 0.3 && local < 0.75 && (
            <g>
              {[
                { from: 0, to: 6 },
                { from: 7, to: 6 },
                { from: 2, to: 1 },
              ].map(({ from, to }) => {
                const lost = alone && to >= NODES / 2;
                const end: Point = [mix(node(to)[0], node((to + 1) % NODES)[0], 0.5), ROW_Y - 40];
                return (
                  <Packet
                    key={`${from}-${to}`}
                    className={lost ? 'result wrong' : 'vio'}
                    size={10}
                    point={along([node(from), end], span(local, 0.3, 0.75))}
                  />
                );
              })}
              <Packet
                className="result wrong"
                size={10}
                point={along([node(3), [node(3)[0], ROW_Y + 60]], span(local, 0.3, 0.75))}
              />
              <text className="t-bad" x={node(3)[0] + 12} y={ROW_Y + 64}>
                no such synapse: dropped
              </text>
            </g>
          )}
          <text className="t-title" x={14} y={224}>
            changed
          </text>
          {Array.from({ length: NODES }, (_, index) => {
            const lit = changed(index) && shown(index) && (applied || frame.phase > 1);
            return (
              <rect
                key={index}
                className={lit ? 'acc' : 'box'}
                x={node(index)[0] - 30}
                y={210}
                width={60}
                height={20}
                rx={2}
                opacity={shown(index) ? 1 : 0.3}
              />
            );
          })}
          <text className="t-soft" x={20} y={254}>
            {tick === 0
              ? 'the edge record of each synapse: marked when a tick changed it, and only marked ones are written'
              : `tick ${tick}: ${plural(writtenCount, 'edge record')} of these ${NODES} changed and written`}
          </text>
        </>
      );
    },
  };
}
