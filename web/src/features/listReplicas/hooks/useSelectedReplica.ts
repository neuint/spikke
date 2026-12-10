import { selectReplicaName, setReplicaName } from '@core/store';
import { useAppDispatch, useAppSelector } from '@core/store/hooks';
import type { Replica } from '@domain/replica';
import { useCallback } from 'react';
import { useGetReplicasQuery } from '../api/replicas.api';
import { REPLICAS_POLLING_INTERVAL } from '../constants';

export type SelectedReplica = {
  replicas: Replica[];
  /** The chosen replica, or the first one while nothing is chosen. */
  replica: Replica | undefined;
  isLoading: boolean;
  select: (name: string) => void;
};

export function useSelectedReplica(): SelectedReplica {
  const dispatch = useAppDispatch();
  const name = useAppSelector(selectReplicaName);
  const { data: replicas = [], isLoading } = useGetReplicasQuery(undefined, {
    pollingInterval: REPLICAS_POLLING_INTERVAL,
  });
  const replica = replicas.find(candidate => candidate.name === name) ?? replicas[0];
  const select = useCallback((next: string) => dispatch(setReplicaName(next)), [dispatch]);
  return { replicas, replica, isLoading, select };
}
