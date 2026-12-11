import { ReplicaState } from '../enums';
import type { Replica } from '../types';

const LABELS: Record<ReplicaState, string> = {
  [ReplicaState.Starting]: 'waiting for the others',
  [ReplicaState.Computing]: 'computing',
  [ReplicaState.WaitingForQuorum]: 'waiting for a quorum',
  [ReplicaState.AtBarrier]: 'at the barrier',
  [ReplicaState.CatchingUp]: 'catching up',
  [ReplicaState.Holding]: 'holding',
  [ReplicaState.Writing]: 'writing its file',
  [ReplicaState.Finished]: 'finished',
  [ReplicaState.NotRunning]: 'not running',
};

/** What tells one replica from every other: names repeat across machines. */
export function replicaKey(replica: Pick<Replica, 'machine' | 'name'>): string {
  return `${replica.machine}/${replica.name}`;
}

export function replicaStateLabel(state: ReplicaState): string {
  return LABELS[state] ?? state;
}
