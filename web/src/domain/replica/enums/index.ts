export enum ReplicaState {
  Computing = 'computing',
  Voted = 'voted',
  WaitingForQuorum = 'waiting_for_quorum',
  CatchingUp = 'catching_up',
  Lagging = 'lagging',
  NotRunning = 'not_running',
}
