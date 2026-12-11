import { ReplicaState } from '../enums';
import type { Replica } from '../types';

const LABELS: Record<ReplicaState, string> = {
  [ReplicaState.Computing]: 'computing',
  [ReplicaState.Voted]: 'voted',
  [ReplicaState.WaitingForQuorum]: 'waiting for a quorum',
  [ReplicaState.CatchingUp]: 'stopped · catching up',
  [ReplicaState.Lagging]: 'lagging',
  [ReplicaState.NotRunning]: 'not running',
};

/** What tells one replica from every other: names repeat across machines. */
export function replicaKey(replica: Pick<Replica, 'machine' | 'name'>): string {
  return `${replica.machine}/${replica.name}`;
}

export function replicaStateLabel(state: ReplicaState): string {
  return LABELS[state] ?? state;
}
