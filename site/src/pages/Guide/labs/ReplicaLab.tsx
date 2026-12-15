import { useRef, useState } from 'react';
import { Controls, Lab, Out, prefersStill, Soft, useFrames } from '../../../components';
import { Button, Checkbox, Select, Slider } from '../../../ds';
import {
  advance,
  type Replica,
  restartTick,
  type Settings,
  start,
  type World,
} from './replicaModel';

const SITES = ['Frankfurt', 'Virginia', 'Singapore'];
const LETTERS = 'abc';
const GROUP_X = [20, 500];
const GROUP_W = 420;
const BAR_X = 130;
const BAR_W = 120;
const ROW_Y = [58, 108, 158];

function status(replica: Replica): string {
  switch (replica.state) {
    case 'run':
      return 'computing';
    case 'off':
      return 'offline';
    case 'synced':
      return 'in step';
    case 'voted':
      return `voted ${replica.vote}`;
    case 'stopped':
      return 'stopped · takes result';
    case 'differs':
      return 'outvoted · takes result';
  }
}

/** What is happening, in a sentence; a wrong commit or a stall comes before the ordinary phases. */
function note(world: World, quorum: number): string {
  for (let g = 0; g < 2; g++) {
    const group = world.groups[g];
    if (group.committed && group.committed !== group.good) {
      return "Q = 1 accepts the first result, and 0c's changed result was first. Everyone now continues from it. Raise Q to 2 and it is outvoted.";
    }
  }
  const stalled = world.groups.findIndex(group => !group.committed && group.stalled);
  if (stalled >= 0) {
    return world.replicas[stalled].some(replica => replica.state === 'off')
      ? `Shard ${stalled} can't commit yet: fewer than ${quorum} replicas returned the same result, and one is missing. The others wait for it instead of going on with an unconfirmed result.`
      : `Shard ${stalled} can't commit: every replica voted and no ${quorum} of them agree. With retries in the network file they would compute the tick again; without, the run stops and prints the votes.`;
  }
  if (world.phase === 'compute') {
    return `All replicas compute tick ${world.tick} in parallel. A shard commits when ${quorum} of them voted for the same digest; whoever is still computing stops.`;
  }
  if (world.phase === 'exchange') {
    return "Both shards committed. The signal batches of the committed results travel to the other shard's replicas, which check them against the votes.";
  }
  return 'Barrier: every replica has the same state and all input for the next tick.';
}

/** Two replica groups voting on each tick, with a quorum to choose and faults to switch on. */
export function ReplicaLab() {
  const [settings, setSettings] = useState<Settings>({ quorum: 2, liar: false, offline: false });
  const [playing, setPlaying] = useState(() => !prefersStill());
  const [speed, setSpeed] = useState(1);
  const world = useRef<World>(start(settings));
  const [, redraw] = useState(0);
  useFrames(seconds => {
    world.current = advance(world.current, seconds * speed, settings);
    redraw(count => count + 1);
  }, playing);
  const change = (next: Settings) => {
    setSettings(next);
    world.current = restartTick(world.current, next);
  };
  const now = world.current;
  return (
    <Lab title="Watch it: two shards, three replicas each">
      <Controls>
        <Button size="small" onClick={() => setPlaying(on => !on)}>
          {playing ? 'Pause' : 'Play'}
        </Button>
        <Button
          size="small"
          variant="bordered"
          onClick={() => {
            world.current = start(settings);
            redraw(count => count + 1);
          }}>
          Restart
        </Button>
        <Select
          className="w-m"
          size="small"
          label="Quorum Q"
          value={String(settings.quorum)}
          onChange={value => change({ ...settings, quorum: Number(value) })}
          options={[
            { value: '1', label: '1 · first wins' },
            { value: '2', label: '2 of 3' },
            { value: '3', label: '3 of 3' },
          ]}
        />
        <Checkbox checked={settings.liar} onChange={liar => change({ ...settings, liar })}>
          0c changes its result
        </Checkbox>
        <Checkbox checked={settings.offline} onChange={offline => change({ ...settings, offline })}>
          1b is offline
        </Checkbox>
        <Slider
          size="small"
          className="w-m"
          label="Speed"
          min={0.25}
          max={3}
          step={0.25}
          value={speed}
          onChange={setSpeed}
        />
        <Soft>tick {now.tick}</Soft>
      </Controls>
      <div className="scroll">
        <svg
          className="drawing"
          viewBox="0 0 940 330"
          role="img"
          aria-label="Two replica groups voting on each tick">
          {now.groups.map((group, g) => {
            const x = GROUP_X[g];
            const votes = now.replicas[g].filter(
              r => r.state === 'voted' || r.state === 'differs',
            ).length;
            const wrong = group.committed !== null && group.committed !== group.good;
            const result = group.committed
              ? `committed ${group.committed}${wrong ? ' · a changed result was accepted' : ` · ${settings.quorum} equal vote${settings.quorum > 1 ? 's' : ''}`}`
              : group.stalled
                ? `no quorum: ${votes} vote(s), ${settings.quorum} equal ones needed`
                : `votes: ${votes} · needs ${settings.quorum} equal`;
            const share = Math.min(1, (now.clock - now.phaseStart) / 1.0);
            const from = x + GROUP_W / 2;
            const to = GROUP_X[1 - g] + GROUP_W / 2;
            return (
              <g key={g}>
                <rect className="panel" x={x} y={10} width={GROUP_W} height={250} />
                <text className="t-title" x={x + 16} y={34}>
                  shard {g} · 3 replicas
                </text>
                {now.replicas[g].map((replica, r) => {
                  const y = ROW_Y[r];
                  const width =
                    replica.state === 'off'
                      ? 0
                      : replica.state === 'run'
                        ? replica.progress * BAR_W
                        : BAR_W;
                  const bar =
                    replica.state === 'stopped' || replica.state === 'synced'
                      ? 'bar-stop'
                      : replica.state === 'differs'
                        ? 'bar-bad'
                        : 'bar-run';
                  return (
                    <g key={r}>
                      <text x={x + 16} y={y + 18}>
                        {g}
                        {LETTERS[r]} · {SITES[r]}
                      </text>
                      <rect className="track" x={x + BAR_X} y={y} width={BAR_W} height={26} />
                      <rect className={bar} x={x + BAR_X} y={y} width={width} height={26} />
                      <text
                        className={replica.state === 'differs' ? 't-bad' : 't-soft'}
                        x={x + BAR_X + BAR_W + 10}
                        y={y + 18}>
                        {status(replica)}
                      </text>
                    </g>
                  );
                })}
                <rect
                  className={`result${group.committed ? (wrong ? ' wrong' : ' done') : ''}`}
                  x={x + 16}
                  y={206}
                  width={GROUP_W - 32}
                  height={40}
                />
                <text className="t-mid" x={x + GROUP_W / 2} y={231}>
                  {result}
                </text>
                {now.phase === 'exchange' && (
                  <rect
                    className="packet"
                    x={from + (to - from) * share - 13}
                    y={g === 0 ? 268 : 296}
                    width={26}
                    height={16}
                  />
                )}
              </g>
            );
          })}
          <text className="t-soft t-mid" x={470} y={290}>
            signal batches of committed ticks cross here
          </text>
        </svg>
      </div>
      <Out>{note(now, settings.quorum)}</Out>
    </Lab>
  );
}
