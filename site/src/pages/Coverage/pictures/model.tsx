import { along, type Point } from '../../Guide/labs/svg';
import type { ModelDetail } from '../catalogue';
import type { Phase } from './animate';
import {
  Box,
  Caption,
  cycleShare,
  type Drawn,
  Packet,
  plural,
  spaceLabel,
  span,
  tickOf,
} from './parts';

// A model and its set-up files: `create` asks the model for each new record and passes it through
// the set-up files in the order given, which set the version byte and the info. Then the ticks:
// the edges send into the inbox (one value a channel), and the neuron reads it and changes its
// info. The version byte is the user's: a tick never writes it.

const BOX_W = 180;
const GAP = 28;
const INFO_WORDS = 4;

export function modelPicture(detail: ModelDetail): Drawn {
  const stages = [`model: ${detail.model}`, ...detail.setups.map(file => `set-up: ${file}`)];
  const ticking = detail.ticks > 0;
  const cycles = Math.min(3, Math.max(1, detail.ticks));
  const phases: Phase[] = [
    {
      label: 'create',
      note:
        detail.setups.length > 0
          ? `create asks the ${detail.model} model for each new node and edge, then passes it through ${detail.setups.join(', then ')}: each sets the version byte and the info, and the later file wins.`
          : `create asks the ${detail.model} model for each new node and edge; with no set-up file every version byte is 0.`,
      seconds: 3,
    },
  ];
  if (ticking) {
    phases.push({
      label: plural(detail.ticks, 'tick'),
      note: `In each tick the edges send into the next inbox, ${plural(detail.channels, 'channel')} a node, and each neuron reads its inbox and changes its info. The version byte is read, never written.`,
      seconds: 2.6 * cycles,
    });
  }
  phases.push({
    label: 'checked',
    note: 'What the test asserts, in the list below.',
    seconds: 3.2,
  });
  const recordX = 20 + stages.length * (BOX_W + GAP);

  return {
    phases,
    height: ticking ? 230 : 130,
    label: `The ${detail.model} model${detail.setups.length ? ` with ${detail.setups.join(', ')}` : ''}`,
    draw: frame => {
      const creating = frame.phase === 0 ? frame.share : 1;
      const inTicks = ticking && frame.phase === 1;
      const tick = ticking ? tickOf(frame, 1, detail.ticks) : 0;
      const local = inTicks ? cycleShare(frame.share, cycles) : 0;
      const stage = Math.min(stages.length, Math.floor(creating * (stages.length + 1)));
      const path: Point[] = stages.map((_, index) => [20 + index * (BOX_W + GAP) + BOX_W / 2, 80]);
      path.push([recordX + 60, 80]);
      const versioned = detail.setups.length > 0 && creating >= 1;
      return (
        <>
          <Caption>
            {`${spaceLabel(detail.space)} · ${plural(detail.edges, 'edge')} per node · ${plural(detail.channels, 'channel')} · ${ticking ? plural(detail.ticks, 'tick') : 'created'}`}
          </Caption>
          {stages.map((title, index) => (
            <g key={title}>
              <Box
                x={20 + index * (BOX_W + GAP)}
                y={52}
                w={BOX_W}
                h={56}
                className={stage > index ? (index === 0 ? 'acc' : 'vio') : 'box'}
                title={title}
                sub={index === 0 ? 'makes the record' : 'sets version, info'}
              />
              <line
                className="wire"
                x1={20 + index * (BOX_W + GAP) + BOX_W}
                y1={80}
                x2={20 + (index + 1) * (BOX_W + GAP)}
                y2={80}
              />
            </g>
          ))}
          <text className="t-title" x={recordX} y={58}>
            a node record
          </text>
          <rect
            className={versioned ? 'vio' : creating >= 1 ? 'acc' : 'box'}
            x={recordX}
            y={66}
            width={26}
            height={28}
            rx={2}
          />
          <text className="t-mid" x={recordX + 13} y={85}>
            v
          </text>
          {Array.from({ length: INFO_WORDS }, (_, word) => (
            <rect
              key={word}
              className={
                tick > 0 && (word === 0 || frame.phase > 1) ? 'warm' : creating >= 1 ? 'acc' : 'box'
              }
              x={recordX + 30 + word * 46}
              y={66}
              width={42}
              height={28}
              rx={2}
            />
          ))}
          <text className="t-soft" x={recordX} y={112}>
            version byte, then 16 info bytes
          </text>
          {frame.phase === 0 && creating < 1 && (
            <Packet point={along(path, span(creating, 0, 0.95))} />
          )}
          {ticking && (
            <g>
              <text className="t-title" x={20} y={150}>
                inbox · {plural(detail.channels, 'channel')}
              </text>
              {Array.from({ length: detail.channels }, (_, channel) => (
                <rect
                  key={channel}
                  className={frame.phase >= 1 && local > 0.45 ? 'warm' : 'box'}
                  x={20 + channel * 54}
                  y={160}
                  width={48}
                  height={26}
                  rx={2}
                />
              ))}
              <text className="t-soft" x={20} y={206}>
                the edges send here; the neuron reads it next tick
              </text>
              <Box
                x={460}
                y={156}
                w={220}
                h={36}
                className={frame.phase >= 1 && local > 0.6 ? 'acc' : 'box'}
                title="neuron: inbox → info"
              />
              {frame.phase === 1 && local < 0.45 && (
                <Packet
                  point={along(
                    [
                      [300, 140],
                      [20 + 24, 173],
                    ],
                    span(local, 0, 0.45),
                  )}
                />
              )}
              {frame.phase === 1 && local >= 0.45 && local < 0.8 && (
                <Packet
                  className="acc"
                  point={along(
                    [
                      [20 + detail.channels * 54, 173],
                      [460, 173],
                    ],
                    span(local, 0.45, 0.8),
                  )}
                />
              )}
              <text className="t-soft" x={700} y={180}>
                {tick > 0 ? `tick ${tick} of ${detail.ticks}` : ''}
              </text>
            </g>
          )}
        </>
      );
    },
  };
}
