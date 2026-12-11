import { selectReplicaName, setReplicaName } from '@core/store';
import { useAppDispatch, useAppSelector } from '@core/store/hooks';
import { type Network, networkOf, networksOf } from '@domain/network';
import { type Replica, replicaKey } from '@domain/replica';
import { useCallback, useMemo } from 'react';
import { useGetReplicasQuery } from '../api/replicas.api';
import { REPLICAS_POLLING_INTERVAL } from '../constants';

export type SelectedReplica = {
  /** Every replica and file on every machine that answers. */
  replicas: Replica[];
  /** The networks those are parts of. */
  networks: Network[];
  /** The chosen replica, or the first one while nothing is chosen. */
  replica: Replica | undefined;
  /** The network the chosen replica is a part of; none for a file that can't be read. */
  network: Network | undefined;
  isLoading: boolean;
  /** Chooses a replica by its key (`replicaKey`). */
  select: (key: string) => void;
};

export function useSelectedReplica(): SelectedReplica {
  const dispatch = useAppDispatch();
  const key = useAppSelector(selectReplicaName);
  const { data: replicas = [], isLoading } = useGetReplicasQuery(undefined, {
    pollingInterval: REPLICAS_POLLING_INTERVAL,
  });
  const networks = useMemo(() => networksOf(replicas), [replicas]);
  const replica = replicas.find(candidate => replicaKey(candidate) === key) ?? replicas[0];
  const network = replica && networkOf(networks, replica);
  const select = useCallback((next: string) => dispatch(setReplicaName(next)), [dispatch]);
  return { replicas, networks, replica, network, isLoading, select };
}
