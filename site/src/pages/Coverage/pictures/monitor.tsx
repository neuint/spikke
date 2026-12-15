import { along, type Point } from '../../Guide/labs/svg';
import type { Case, MonitorDetail } from '../catalogue';
import type { Frame, Phase } from './animate';
import { Box, Caption, cycleShare, type Drawn, Packet, span } from './parts';

// The monitor: the browser asks it on 127.0.0.1 with the token; it reads the files (never holding
// a lock between requests) or asks the run that holds one over the run's socket; a second machine
// is asked over the link, which accepts only the keys it was given. The test helper is drawn as
// what it is: the test client putting a chunked answer back together.

type Rect = [number, number, number, number];

const BROWSER: Rect = [20, 60, 160, 58];
const MONITOR: Rect = [280, 60, 190, 58];
const RIGHT_X = 580;
const RIGHT_W = 300;

/** Where file `index` of machine 0 (this one) or 1 (the peer) is listed. */
const fileBox = (index: number, machine: 0 | 1): Rect => [
  RIGHT_X,
  (machine === 0 ? 54 : 214) + index * 30,
  RIGHT_W,
  24,
];

/** The files a machine's monitor lists, one under the other. */
function Files({ names, machine }: { names: string[]; machine: 0 | 1 }) {
  return names.map((file, index) => {
    const [x, y, w, h] = fileBox(index, machine);
    return (
      <g key={file}>
        <rect className="box" x={x} y={y} width={w} height={h} rx={3} />
        <text x={x + 10} y={y + 16}>
          {file}
        </text>
      </g>
    );
  });
}

const centre = ([x, y, w, h]: Rect): Point => [x + w / 2, y + h / 2];

function helperPicture(): Drawn {
  const chunks = ['{"minu', 'tes";ext=1', '":[]}'];
  const phases: Phase[] = [
    {
      label: 'set-up',
      note: 'No binary runs: the test feeds the test client’s dechunk an HTTP chunked body of three chunks, the middle one with an extension.',
      seconds: 2,
    },
    {
      label: 'dechunk',
      note: 'The chunks come in one after another and are joined; the extension is dropped. Then a body of only the last chunk.',
      seconds: 3.4,
    },
    { label: 'checked', note: 'What the test asserts, in the list below.', seconds: 3 },
  ];
  return {
    phases,
    height: 170,
    label: 'The test client joining the chunks of a chunked answer',
    draw: frame => {
      const share = frame.phase === 1 ? frame.share : frame.phase > 1 ? 1 : 0;
      return (
        <>
          <Caption>a check of the test harness, not of spikke</Caption>
          <Box x={20} y={60} w={200} h={58} title="chunked body" sub="3 chunks, then 0" />
          <Box
            x={350}
            y={60}
            w={180}
            h={58}
            className={share >= 1 ? 'acc' : 'box'}
            title="dechunk"
            sub="the test client"
          />
          <Box
            x={660}
            y={60}
            w={220}
            h={58}
            className={share >= 1 ? 'acc' : 'panel'}
            title={share >= 1 ? '{"minutes":[]}' : '…'}
            sub="the body put back"
          />
          {chunks.map((chunk, index) => {
            const local = span(share, index * 0.28, index * 0.28 + 0.3);
            if (local <= 0 || local >= 1) return null;
            const point = along(
              [
                [220, 89],
                [350, 89],
              ],
              local,
            );
            return (
              <g key={chunk}>
                <Packet point={point} />
                <text className="t-soft t-mid" x={point[0]} y={point[1] - 14}>
                  {chunk}
                </text>
              </g>
            );
          })}
        </>
      );
    },
  };
}

export function monitorPicture(test: Case, detail: MonitorDetail): Drawn {
  if (test.mode === 'helper') return helperPicture();
  const two = detail.machines > 1;
  const files = detail.files.slice(0, 4);
  const fileRows = Math.max(1, files.length);
  const filesH = fileRows * 30;
  const runY = 54 + filesH + 10;
  const height = two ? 300 : Math.max(200, runY + (detail.run === 'none' ? 10 : 70));
  const peer: Rect = [280, 210, 190, 58];
  const phases: Phase[] = [
    {
      label: 'set-up',
      note: `${two ? `${detail.machines} monitors, each with a key pair, list each other in their peers files` : 'spikke monitor starts'} over ${files.join(', ') || 'its files'}${detail.run === 'one process' ? '; a run of one process holds a file and answers for it on its socket' : detail.run === 'replicas' ? '; replicas run and answer for their files on their sockets' : ''}.`,
      seconds: 2.4,
    },
    {
      label: 'requests',
      note: two
        ? 'The browser asks its own monitor on 127.0.0.1 with the token; what is on the other machine is asked for over the link, which accepts only the keys listed.'
        : `The browser asks on 127.0.0.1 with the token; the monitor reads the file${detail.run === 'none' ? ' and lets go of it' : ', or asks the run that holds it, which copies its records only between two ticks'}.`,
      seconds: 4.4,
    },
    { label: 'checked', note: 'What the test asserts, in the list below.', seconds: 3.2 },
  ];
  const peerFiles = two ? files.slice(Math.ceil(files.length / 2)) : [];
  const ownFiles = two ? files.slice(0, Math.ceil(files.length / 2)) : files;
  const runBox: Rect = [RIGHT_X, runY, RIGHT_W, 50];

  return {
    phases,
    height,
    label: `A monitor over ${files.join(', ')}${two ? ' and a second machine' : ''}`,
    draw: (frame: Frame) => {
      const cycles = 2;
      const local = frame.phase === 1 ? cycleShare(frame.share, cycles) : 0;
      const remote = two && frame.phase === 1 && frame.share * cycles >= 1;
      const target: Point = remote
        ? centre(peerFiles.length > 0 ? fileBox(0, 1) : peer)
        : detail.run !== 'none'
          ? centre(runBox)
          : centre(fileBox(0, 0));
      const path: Point[] = remote
        ? [centre(BROWSER), centre(MONITOR), centre(peer), target]
        : [centre(BROWSER), centre(MONITOR), target];
      const going = local < 0.5;
      const point = along(
        going ? path : [...path].reverse(),
        span(going ? local * 2 : (local - 0.5) * 2, 0, 1),
      );
      return (
        <>
          <Caption>
            {`${detail.machines} machine${two ? 's' : ''} · ${detail.files.length} file${detail.files.length === 1 ? '' : 's'} · ${detail.run === 'none' ? 'no run' : detail.run === 'one process' ? 'a run of one process' : 'replicas running'}`}
          </Caption>
          <Box
            x={BROWSER[0]}
            y={BROWSER[1]}
            w={BROWSER[2]}
            h={BROWSER[3]}
            title="browser"
            sub="token · 127.0.0.1"
          />
          <Box
            x={MONITOR[0]}
            y={MONITOR[1]}
            w={MONITOR[2]}
            h={MONITOR[3]}
            className="acc"
            title={two ? 'monitor a' : 'spikke monitor'}
            sub="reads only"
          />
          <line className="wire" x1={BROWSER[0] + BROWSER[2]} y1={89} x2={MONITOR[0]} y2={89} />
          <line className="wire dash" x1={MONITOR[0] + MONITOR[2]} y1={89} x2={RIGHT_X} y2={89} />
          <Files names={ownFiles} machine={0} />
          {detail.run !== 'none' && (
            <Box
              x={runBox[0]}
              y={runBox[1]}
              w={runBox[2]}
              h={runBox[3]}
              className={frame.phase >= 1 ? 'warm' : 'box'}
              title={
                detail.run === 'one process' ? 'the run · its socket' : 'replicas · their sockets'
              }
              sub="answers between two ticks"
            />
          )}
          {two && (
            <g>
              <Box
                x={peer[0]}
                y={peer[1]}
                w={peer[2]}
                h={peer[3]}
                className="vio"
                title="monitor b"
                sub="another machine"
              />
              <line
                className="barrier"
                x1={MONITOR[0] + MONITOR[2] / 2}
                y1={MONITOR[1] + MONITOR[3]}
                x2={peer[0] + peer[2] / 2}
                y2={peer[1]}
              />
              <text className="t-vio" x={MONITOR[0] + MONITOR[2] / 2 + 10} y={168}>
                the link: TLS 1.3, listed keys only
              </text>
              <Files names={peerFiles} machine={1} />
              <line className="wire dash" x1={peer[0] + peer[2]} y1={239} x2={RIGHT_X} y2={239} />
            </g>
          )}
          {frame.phase === 1 && <Packet point={point} className={going ? 'packet' : 'acc'} />}
        </>
      );
    },
  };
}
