// A model of two replica groups voting on each tick: the protocol of the proposal with made-up
// compute times. Pure: `advance` moves a world on by some seconds.

export const REPLICAS = 3;
/** Seconds each replica needs for a tick, by group. Replica 0c is fast, so that its lie is first. */
const BASE = [
  [2.6, 3.3, 4.2],
  [3.0, 2.3, 3.9],
];

export type Settings = { quorum: number; liar: boolean; offline: boolean };
export type ReplicaState = 'run' | 'off' | 'voted' | 'stopped' | 'synced' | 'differs';
export type Replica = {
  state: ReplicaState;
  duration: number;
  vote: string;
  progress: number;
  stoppedAt: number;
};
export type Group = { committed: string | null; at: number; good: string; stalled: boolean };
export type Phase = 'compute' | 'exchange' | 'barrier';
export type World = {
  tick: number;
  clock: number;
  phase: Phase;
  phaseStart: number;
  seed: number;
  replicas: Replica[][];
  groups: Group[];
};

const hex = (value: number) => (value >>> 0).toString(16).padStart(4, '0').slice(-4);

function startTick(tick: number, seed: number, settings: Settings): World {
  let next = seed;
  const random = () => {
    next = (next * 16807) % 2147483647;
    return next / 2147483647;
  };
  const good = hex(Math.imul(tick, 2654435761) >>> 12);
  const replicas: Replica[][] = [];
  const groups: Group[] = [];
  for (let g = 0; g < 2; g++) {
    groups.push({ committed: null, at: 0, good, stalled: false });
    const row: Replica[] = [];
    for (let r = 0; r < REPLICAS; r++) {
      const lies = settings.liar && g === 0 && r === 2;
      row.push({
        state: settings.offline && g === 1 && r === 1 ? 'off' : 'run',
        duration: lies ? 1.5 : BASE[g][r] * (0.85 + random() * 0.4),
        vote: lies ? hex(Math.imul(tick + 99, 40503) >>> 3) : good,
        progress: 0,
        stoppedAt: 0,
      });
    }
    replicas.push(row);
  }
  return { tick, clock: 0, phase: 'compute', phaseStart: 0, seed: next, replicas, groups };
}

export function start(settings: Settings): World {
  return startTick(1, 7, settings);
}

/** The same tick again from its beginning: what a change of the settings does. */
export function restartTick(world: World, settings: Settings): World {
  return startTick(world.tick, world.seed, settings);
}

/** The world `seconds` later. It changes `world` and returns it, or returns the next tick's world. */
export function advance(world: World, seconds: number, settings: Settings): World {
  world.clock += seconds;
  const { clock, groups, replicas } = world;
  if (world.phase === 'compute') {
    for (let g = 0; g < 2; g++) {
      const group = groups[g];
      for (const replica of replicas[g]) {
        if (replica.state === 'run') {
          replica.progress = Math.min(1, clock / replica.duration);
          if (replica.progress >= 1) replica.state = 'voted';
        } else if (replica.state === 'stopped' && clock - replica.stoppedAt > 0.7) {
          replica.state = 'synced';
        }
      }
      if (group.committed) continue;
      const counts = new Map<string, number>();
      for (const replica of replicas[g]) {
        if (replica.state === 'voted')
          counts.set(replica.vote, (counts.get(replica.vote) ?? 0) + 1);
      }
      for (const [digest, votes] of counts) {
        if (votes >= settings.quorum) {
          group.committed = digest;
          group.at = clock;
        }
      }
      if (group.committed) {
        for (const replica of replicas[g]) {
          if (replica.state === 'run') {
            replica.state = 'stopped';
            replica.stoppedAt = clock;
          } else if (replica.state === 'voted' && replica.vote !== group.committed) {
            replica.state = 'differs';
          }
        }
      } else {
        group.stalled = !replicas[g].some(replica => replica.state === 'run');
      }
    }
    if (
      groups[0].committed &&
      groups[1].committed &&
      clock > Math.max(groups[0].at, groups[1].at) + 0.9
    ) {
      world.phase = 'exchange';
      world.phaseStart = clock;
    }
  } else if (world.phase === 'exchange' && clock - world.phaseStart > 1.0) {
    world.phase = 'barrier';
    world.phaseStart = clock;
  } else if (world.phase === 'barrier' && clock - world.phaseStart > 0.6) {
    return startTick(world.tick + 1, world.seed, settings);
  }
  return world;
}
