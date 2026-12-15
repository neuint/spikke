/** What a replica is doing, as `spikke monitor` names it (`page_state` in `rust/src/commands/replica/`). */
export enum ReplicaState {
  Starting = 'starting',
  Computing = 'computing',
  WaitingForQuorum = 'waiting_for_quorum',
  AtBarrier = 'at_barrier',
  CatchingUp = 'catching_up',
  Holding = 'holding',
  Writing = 'writing',
  Finished = 'finished',
  NotRunning = 'not_running',
}
