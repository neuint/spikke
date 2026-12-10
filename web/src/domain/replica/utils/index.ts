import { ReplicaState } from '../enums';

const LABELS: Record<ReplicaState, string> = {
  [ReplicaState.Computing]: 'computing',
  [ReplicaState.Voted]: 'voted',
  [ReplicaState.WaitingForQuorum]: 'waiting for a quorum',
  [ReplicaState.CatchingUp]: 'stopped · catching up',
  [ReplicaState.Lagging]: 'lagging',
  [ReplicaState.NotRunning]: 'not running',
};

export function replicaStateLabel(state: ReplicaState): string {
  return LABELS[state] ?? state;
}
