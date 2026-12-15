import { along, type Point } from '../../Guide/labs/svg';
import type { Case, ReplicaDetail, VoteShard, VotesDetail } from '../catalogue';
import type { Frame, Phase } from './animate';
import {
  bezier,
  bezierPath,
  Caption,
  cycleShare,
  type Drawn,
  Mark,
  Packet,
  plural,
  span,
  tickOf,
} from './parts';

// Replicas that vote on every tick. Each shard is a column of its replicas: a bar for the tick
// each computes, the vote it signs, and the tally: committed when `quorum` votes are the same.
// What the test sets up changes the picture: a replica that lies or has a fault is outvoted and
// takes the result (or the blocks that differ), a slow one takes the first result, one that was
// away replays the log, a late one syncs and joins, cut-off ones talk through a relay, a tick
// without a quorum is computed again or commits nothing, a Ctrl-C stops everyone at one tick.

type SceneKind = 'setup' | 'tick' | 'run' | 'away' | 'back' | 'join' | 'stop' | 'checked';

interface Scene extends Phase {
  kind: SceneKind;
  /** The ticks the scene goes through (one for a `tick`). */
  from: number;
  to: number;
}

const COLUMN_TOP = 40;
const ROW_H = 46;
const BAR_W = 120;

const names = (replicas: ReplicaDetail[]) => replicas.map(replica => replica.name).join(', ');

function honestAt(replica: ReplicaDetail, tick: number): boolean {
  if (replica.role === 'lies') return tick < (replica.fromTick ?? 1);
  if (replica.role === 'fault') return tick !== (replica.fromTick ?? 1);
  return true;
}

/** The share of a tick at which `replica` has computed it: a slow one later. */
function finishOf(replica: ReplicaDetail): number {
  if (replica.role !== 'slow') return 0.4;
  return 0.4 + Math.min(0.35, 0.15 + ((replica.delayMs ?? 300) / 1500) * 0.35);
}

/** The scenes of a run, from its detail: each special tick gets one, the rest run through. */
function scenesOf(detail: VotesDetail, test: Case): Scene[] {
  const all = detail.shards.flatMap(shard => shard.replicas);
  const scenes: Scene[] = [];
  const shardLines = detail.shards
    .map(
      (shard, k) =>
        `shard ${k}: ${names(shard.replicas)}${shard.replicas.length > 1 ? `, quorum ${shard.quorum}` : ''}`,
    )
    .join('; ');
  scenes.push({
    kind: 'setup',
    label: 'set-up',
    note: `The network file: ${shardLines}. Each replica signs its votes with its own key${detail.retries ? `; retries ${detail.retries}` : ''}.`,
    seconds: 2.4,
    from: 0,
    to: 0,
  });
  let done = 0;
  const runTo = (to: number) => {
    if (to <= done) return;
    scenes.push({
      kind: 'run',
      label: to === done + 1 ? `tick ${to}` : `ticks ${done + 1}–${to}`,
      note:
        to === done + 1
          ? `Tick ${to}: every replica computes, signs a vote for the digest of its result, and a shard commits when its quorum voted the same.`
          : `Ticks ${done + 1} to ${to}: every replica computes each tick and votes; each shard commits its tick, and the signal batches cross at the barrier.`,
      seconds: to === done + 1 ? 3.2 : 4.2,
      from: done + 1,
      to,
    });
    done = to;
  };
  const special = (tick: number, label: string, note: string) => {
    runTo(tick - 1);
    scenes.push({ kind: 'tick', label, note, seconds: 4.2, from: tick, to: tick });
    done = tick;
  };

  const stopped = all.find(replica => replica.role === 'stopped');
  const events: { tick: number; replica?: ReplicaDetail; manifest?: boolean }[] = [];
  for (const replica of all) {
    if (replica.role === 'lies' || replica.role === 'fault' || replica.role === 'away') {
      events.push({ tick: replica.fromTick ?? 1, replica });
    }
    if (replica.role === 'late' && replica.fromTick === undefined)
      events.push({ tick: 2, replica });
  }
  if (detail.manifestChangeAt !== undefined) {
    events.push({ tick: detail.manifestChangeAt, manifest: true });
  }
  events.sort((a, b) => a.tick - b.tick);

  let ended = false;
  for (const event of events) {
    if (ended) break;
    const replica = event.replica;
    if (event.manifest) {
      const joining = all.filter(r => r.role === 'late' && r.fromTick === event.tick);
      runTo(event.tick - 1);
      scenes.push({
        kind: 'join',
        label: `tick ${event.tick}: next network file`,
        note: `The run's replicas change through <network file>.next with "from: ${event.tick}": ${names(joining)} ${joining.length === 1 ? 'joins' : 'join'} from tick ${event.tick}, and every tick is judged by the network file that held for it.`,
        seconds: 4,
        from: event.tick,
        to: event.tick,
      });
      done = event.tick;
    } else if (replica?.role === 'late') {
      runTo(1);
      scenes.push({
        kind: 'join',
        label: `${replica.name} joins`,
        note: `${replica.name} starts after the others: it catches up (sync, or the votes and batches of the log) and votes with them from the tick it reached.`,
        seconds: 4,
        from: done + 1,
        to: done + 1,
      });
      done += 1;
    } else if (replica?.role === 'away') {
      const from = event.tick;
      runTo(from - 1);
      scenes.push({
        kind: 'away',
        label: `${replica.name} away`,
        note: `From tick ${from} ${replica.name} is away; the others go on (quorum ${detail.shards.find(s => s.replicas.includes(replica))?.quorum}).`,
        seconds: 3.4,
        from,
        to: from + 4,
      });
      scenes.push({
        kind: 'back',
        label: `${replica.name} back`,
        note: `${replica.name} comes back and computes the ticks it missed from the votes and batches the others kept (the log), then votes again.`,
        seconds: 3.4,
        from: from + 5,
        to: from + 5,
      });
      done = from + 5;
    } else if (replica?.role === 'lies' || replica?.role === 'fault') {
      const shard = detail.shards.find(s => s.replicas.includes(replica)) as VoteShard;
      const honest = shard.replicas.filter(r => honestAt(r, event.tick)).length;
      const reachable = honest >= shard.quorum;
      const what =
        replica.role === 'lies'
          ? `${replica.name} votes for a result it did not compute`
          : `one bit of what ${replica.name} computed flips`;
      const then = reachable
        ? replica.role === 'lies'
          ? `the quorum of ${shard.quorum} commits the others' result and ${replica.name} is outvoted.`
          : `the quorum of ${shard.quorum} commits and ${replica.name} takes only the digest blocks that differ.`
        : detail.retries
          ? `no group can reach ${shard.quorum} any more, so every replica computes the tick again from the records before it, and then they agree.`
          : `no group reaches ${shard.quorum}: the tick is not committed, and every replica stops.`;
      special(
        event.tick,
        `tick ${event.tick}: ${replica.role === 'lies' ? 'a lie' : 'a fault'}`,
        `Tick ${event.tick}: ${what}; ${then}`,
      );
      if (!reachable && !detail.retries) ended = true;
    }
  }
  if (stopped && !ended) {
    const at = stopped.fromTick ?? 1;
    runTo(at);
    scenes.push({
      kind: 'stop',
      label: `Ctrl-C at ${stopped.name}`,
      note: `A Ctrl-C at ${stopped.name} from tick ${at} on: every replica stops at the same tick and writes its file there.`,
      seconds: 3.4,
      from: done,
      to: done,
    });
    ended = true;
  }
  if (!ended) runTo(detail.ticks);
  scenes.push({
    kind: 'checked',
    label: 'checked',
    note: `What the test asserts, in the list below${test.voting ? '' : ' (no shard has two replicas: nothing is outvoted)'}.`,
    seconds: 3.2,
    from: done,
    to: done,
  });
  return scenes;
}

function tallyText({
  scene,
  failed,
  waits,
  retrying,
  done,
  local,
  tick,
  quorum,
}: {
  scene: Scene;
  failed: boolean;
  /** Another shard can't commit the tick: this one waits for it, then stops. */
  waits: boolean;
  retrying: boolean;
  done: boolean;
  local: number;
  tick: number;
  quorum: number;
}): string {
  if (failed) return 'no quorum: nothing committed';
  if (waits)
    return scene.kind === 'checked' ? `stopped at tick ${tick - 1}` : 'waits for the other shards';
  if (retrying && local < 0.5) return local >= 0.45 ? 'no quorum possible: again' : 'votes…';
  if (scene.kind === 'setup') return `quorum ${quorum}`;
  if (scene.kind === 'stop') return 'stopped, all at one tick';
  if (done)
    return scene.kind === 'join' || scene.kind === 'back' ? 'in step' : `tick ${tick} committed`;
  return 'votes…';
}

interface Look {
  present: boolean;
  /** The share of the tick the bar has reached (0 to 1). */
  progress: number;
  bar: 'bar-run' | 'bar-bad' | 'bar-stop';
  status: string;
  bad: boolean;
}

/** The shortest way from `a` to `b` that avoids every pair cut off from each other. */
function relayPath(a: string, b: string, all: ReplicaDetail[]): string[] {
  const cut = (x: string, y: string) =>
    all.some(
      replica =>
        (replica.name === x && replica.cutOff?.includes(y)) ||
        (replica.name === y && replica.cutOff?.includes(x)),
    );
  const previous = new Map<string, string>([[a, a]]);
  const queue = [a];
  while (queue.length > 0) {
    const here = queue.shift() as string;
    if (here === b) break;
    for (const next of all) {
      if (!previous.has(next.name) && !cut(here, next.name)) {
        previous.set(next.name, here);
        queue.push(next.name);
      }
    }
  }
  if (!previous.has(b)) return [];
  const path = [b];
  while (path[0] !== a) path.unshift(previous.get(path[0]) as string);
  return path;
}

export function votesPicture(test: Case, detail: VotesDetail): Drawn {
  const scenes = scenesOf(detail, test);
  const all = detail.shards.flatMap(shard => shard.replicas);
  const rows = Math.max(...detail.shards.map(shard => shard.replicas.length));
  const columnW = 860 / detail.shards.length;
  const tallyY = COLUMN_TOP + 34 + rows * ROW_H + 6;
  const barrierY = tallyY + 58;
  const laneTop = tallyY + 40 + (detail.shards.length > 1 ? 44 : 10);
  const cutPairs: [string, string][] = [];
  for (const replica of all) {
    for (const other of replica.cutOff ?? []) {
      const known = cutPairs.some(
        ([x, y]) => (x === other && y === replica.name) || (x === replica.name && y === other),
      );
      if (!known) cutPairs.push([replica.name, other]);
    }
  }
  // Who can reach whom, in a lane of its own under the shards, when some replicas can't.
  const laneY = laneTop + 50;
  const height = cutPairs.length > 0 ? laneTop + 100 : laneTop;
  const laneX = new Map(
    all.map((replica, index) => [replica.name, 130 + (index * 680) / Math.max(1, all.length - 1)]),
  );
  const joinScene = scenes.findIndex(scene => scene.kind === 'join');
  function look(
    replica: ReplicaDetail,
    shard: VoteShard,
    scene: Scene,
    index: number,
    local: number,
    tick: number,
  ): Look {
    const late = replica.role === 'late';
    const joining =
      late &&
      scene.kind === 'join' &&
      (replica.fromTick === undefined || replica.fromTick === scene.from);
    if (scene.kind === 'setup') {
      return {
        present: !late || joinScene < 0,
        progress: 0,
        bar: 'bar-run',
        status: late ? 'starts later' : replica.tier ? `tier: ${replica.tier}` : 'ready',
        bad: false,
      };
    }
    if (late && !joining && index < joinScene) {
      return { present: false, progress: 0, bar: 'bar-run', status: 'not started yet', bad: false };
    }
    if (joining) {
      return {
        present: true,
        progress: span(local, 0, 0.8),
        bar: 'bar-stop',
        status: local < 0.8 ? 'catches up to the run' : 'votes with the others',
        bad: false,
      };
    }
    if (replica.role === 'away' && scene.kind === 'away') {
      return {
        present: false,
        progress: 0,
        bar: 'bar-run',
        status: `away from tick ${scene.from}`,
        bad: false,
      };
    }
    if (replica.role === 'away' && scene.kind === 'back') {
      return {
        present: true,
        progress: span(local, 0, 0.8),
        bar: 'bar-stop',
        status: local < 0.8 ? 'replays the missed ticks from the log' : 'votes again',
        bad: false,
      };
    }
    if (scene.kind === 'stop') {
      return {
        present: true,
        progress: 0.5,
        bar: 'bar-stop',
        status: replica.role === 'stopped' ? 'Ctrl-C here: stops' : 'stops at the same tick',
        bad: false,
      };
    }
    if (scene.kind === 'checked' && stuck(tick, index)) {
      return {
        present: true,
        progress: 0,
        bar: 'bar-run',
        status: `stops at tick ${tick - 1}`,
        bad: false,
      };
    }
    if (scene.kind === 'checked') {
      return { present: true, progress: 1, bar: 'bar-run', status: `at tick ${tick}`, bad: false };
    }
    // A tick (or each tick of a run): compute, vote, commit.
    const honest = honestAt(replica, tick);
    const finish = finishOf(replica);
    const committed = commitShare(shard, tick, index);
    const retrying = committed === null && detail.retries && scene.kind === 'tick';
    if (retrying) {
      // Twice through: no group can reach the quorum, so all compute again (the fault was once).
      const first = local < 0.5;
      const part = first ? local / 0.5 : (local - 0.5) / 0.5;
      return {
        present: true,
        progress: span(part, 0, finish),
        bar: first && !honest ? 'bar-bad' : 'bar-run',
        status: first
          ? part < finish
            ? 'computes'
            : honest
              ? 'voted: no quorum'
              : 'voted: its digest differs'
          : part < finish
            ? 'computes again (attempt 2)'
            : 'voted: agrees',
        bad: first && !honest,
      };
    }
    if (!honest) {
      const outvoted = committed !== null && local >= committed;
      return {
        present: true,
        progress: span(local, 0, 0.4),
        bar: 'bar-bad',
        status: outvoted
          ? replica.role === 'lies'
            ? 'outvoted: takes the result'
            : 'takes only the blocks that differ'
          : local < 0.4
            ? replica.role === 'lies'
              ? 'will vote for a made-up digest'
              : 'computes, one bit flipped'
            : 'voted: its digest differs',
        bad: true,
      };
    }
    if (committed !== null && local >= committed && finish > committed + 1e-9) {
      return {
        present: true,
        progress: span(committed, 0, finish),
        bar: 'bar-stop',
        status: 'takes the first committed result',
        bad: false,
      };
    }
    return {
      present: true,
      progress: span(local, 0, finish),
      bar: 'bar-run',
      status:
        local < finish
          ? replica.role === 'slow'
            ? `computes (${replica.delayMs} ms late)`
            : 'computes'
          : committed === null
            ? 'voted: no quorum'
            : 'voted',
      bad: false,
    };
  }

  /** Whether some shard can't commit tick `tick` and nothing will compute it again. */
  function stuck(tick: number, index: number): boolean {
    return !detail.retries && detail.shards.some(shard => commitShare(shard, tick, index) === null);
  }

  /** Whether `replica` takes part in the tick of phase `index`: not before it joins, nor while away. */
  function inRun(replica: ReplicaDetail, index: number): boolean {
    if (replica.role === 'late' && joinScene >= 0 && index <= joinScene) return false;
    const kind = scenes[index].kind;
    return !(replica.role === 'away' && (kind === 'away' || kind === 'back'));
  }

  /**
   * The share of a tick at which `shard` commits it, or null when no quorum can. Before a late
   * replica joins, the shard commits with the replicas it has (the network file of that time).
   */
  function commitShare(shard: VoteShard, tick: number, index: number): number | null {
    const present = shard.replicas.filter(replica => inRun(replica, index));
    const quorum =
      present.length < shard.replicas.length
        ? Math.min(shard.quorum, present.length)
        : shard.quorum;
    const finishes = present.filter(replica => honestAt(replica, tick)).map(finishOf);
    finishes.sort((a, b) => a - b);
    return quorum > 0 && finishes.length >= quorum ? finishes[quorum - 1] : null;
  }

  return {
    phases: scenes,
    height,
    label: `Replicas of ${detail.shards.length} shards voting on every tick`,
    draw: (frame: Frame) => {
      const scene = scenes[frame.phase];
      const cycles = scene.kind === 'run' ? Math.min(3, scene.to - scene.from + 1) : 1;
      const local = scene.kind === 'run' ? cycleShare(frame.share, cycles) : frame.share;
      // A run (or the ticks a replica is away) counts through its ticks; any other scene is one.
      const tick =
        scene.kind === 'run' || scene.kind === 'away'
          ? scene.from - 1 + tickOf(frame, frame.phase, scene.to - scene.from + 1)
          : scene.to;
      const ticking = scene.kind === 'run' || scene.kind === 'tick';
      const stalled = stuck(tick, frame.phase);
      return (
        <>
          <Caption>
            {`${detail.space} · ${plural(detail.edges, 'edge')} per node · ${detail.ticks === 100000 ? 'until a Ctrl-C' : plural(detail.ticks, 'tick')}${tick > 0 ? ` · tick ${tick}` : ''}${detail.manifestChangeAt ? ` · next network file from tick ${detail.manifestChangeAt}` : ''}`}
          </Caption>
          {detail.shards.map((shard, k) => {
            const x = 20 + k * columnW;
            const committed = commitShare(shard, tick, frame.phase);
            const retrying = committed === null && detail.retries && scene.kind === 'tick';
            const done =
              !stalled &&
              (ticking
                ? retrying
                  ? local >= 0.5 + 0.5 * 0.45
                  : committed !== null && local >= committed
                : scene.kind !== 'setup' && scene.kind !== 'stop');
            const failed =
              committed === null &&
              !detail.retries &&
              (ticking ? local >= 0.45 : scene.kind === 'checked');
            const waits =
              stalled && !failed && (ticking ? local >= 0.45 : scene.kind === 'checked');
            const sum =
              shard.replicas.length > 1
                ? `${shard.quorum} of ${shard.replicas.length} must agree`
                : 'one replica';
            return (
              <g key={k}>
                <rect
                  className="panel"
                  x={x + 6}
                  y={COLUMN_TOP}
                  width={columnW - 12}
                  height={tallyY + 40 - COLUMN_TOP}
                  rx={4}
                />
                <text className="t-title" x={x + 16} y={COLUMN_TOP + 20}>
                  shard {k} · {sum}
                </text>
                {shard.replicas.map((replica, r) => {
                  const y = COLUMN_TOP + 34 + r * ROW_H;
                  const now = look(replica, shard, scene, frame.phase, local, tick);
                  return (
                    <g key={replica.name} opacity={now.present ? 1 : 0.35}>
                      <text className="t-title" x={x + 16} y={y + 18}>
                        {replica.name}
                      </text>
                      {replica.tier && (
                        <text className="t-soft" x={x + 44} y={y + 18}>
                          {replica.tier}
                        </text>
                      )}
                      <rect className="track" x={x + 80} y={y + 6} width={BAR_W} height={16} />
                      <rect
                        className={now.bar}
                        x={x + 80}
                        y={y + 6}
                        width={BAR_W * Math.min(1, now.progress)}
                        height={16}
                      />
                      <text className={now.bad ? 't-bad' : 't-soft'} x={x + 16} y={y + 37}>
                        {now.status}
                      </text>
                    </g>
                  );
                })}
                <rect
                  className={`result${done ? ' done' : failed ? ' wrong' : ''}`}
                  x={x + 16}
                  y={tallyY}
                  width={columnW - 32}
                  height={28}
                  rx={3}
                />
                <text className="t-mid" x={x + columnW / 2} y={tallyY + 18}>
                  {tallyText({
                    scene,
                    failed,
                    waits,
                    retrying: Boolean(retrying),
                    done,
                    local,
                    tick,
                    quorum: shard.quorum,
                  })}
                </text>
              </g>
            );
          })}
          {cutPairs.length > 0 && (
            <g>
              <text className="t-title" x={14} y={laneY + 4}>
                links
              </text>
              {cutPairs.map(([a, b]) => {
                const from = laneX.get(a) as number;
                const to = laneX.get(b) as number;
                return (
                  <g key={`${a}-${b}`}>
                    <path
                      className="cv-cut"
                      d={bezierPath(
                        [from, laneY - 14],
                        [(from + to) / 2, laneY - 54],
                        [to, laneY - 14],
                      )}
                    />
                    <text className="t-bad t-mid" x={(from + to) / 2} y={laneY - 30}>
                      ✗
                    </text>
                  </g>
                );
              })}
              {cutPairs.map(([a, b]) => {
                const path = relayPath(a, b, all);
                if (path.length < 3) return null;
                const points: Point[] = [];
                for (let hop = 1; hop < path.length; hop++) {
                  const from = laneX.get(path[hop - 1]) as number;
                  const to = laneX.get(path[hop]) as number;
                  points.push(
                    ...bezier(
                      [from, laneY + 14],
                      [(from + to) / 2, laneY + 50],
                      [to, laneY + 14],
                      12,
                    ),
                  );
                }
                return (
                  <g key={`relay ${a}-${b}`}>
                    <polyline
                      className="cv-relay"
                      points={points.map(point => point.join(',')).join(' ')}
                    />
                    {ticking && local > 0.1 && local < 0.9 && (
                      <Packet
                        className="vio"
                        size={10}
                        point={along(points, span(local, 0.1, 0.9))}
                      />
                    )}
                  </g>
                );
              })}
              {all.map(replica => (
                <g key={replica.name}>
                  <circle className="n-ring" cx={laneX.get(replica.name)} cy={laneY} r={14} />
                  <text className="t-mid" x={laneX.get(replica.name)} y={laneY + 4}>
                    {replica.name}
                  </text>
                </g>
              ))}
              <text className="t-soft" x={14} y={height - 6}>
                ✗ cut off · violet: the question passed on through a relay
              </text>
            </g>
          )}
          {ticking && detail.shards.length > 1 && local >= 0.8 && !stalled && (
            <g>
              {detail.shards.map((_, k) => {
                const from: Point = [20 + k * columnW + columnW / 2, barrierY];
                const to: Point = [
                  20 + ((k + 1) % detail.shards.length) * columnW + columnW / 2,
                  barrierY,
                ];
                return <Packet key={k} point={along([from, to], span(local, 0.8, 1))} />;
              })}
              <text className="t-soft" x={20} y={barrierY + 22}>
                barrier: the committed batches cross to the other shards
              </text>
            </g>
          )}
          {scene.kind === 'checked' && stalled && (
            <Mark x={20} y={Math.min(barrierY + 8, height - 6)} ok={false}>
              no quorum: the tick is not committed, and every replica stops
            </Mark>
          )}
        </>
      );
    },
  };
}
