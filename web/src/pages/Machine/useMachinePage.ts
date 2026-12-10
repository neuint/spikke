import { useSelectedReplica } from '@features/listReplicas';

export function useMachinePage() {
  const { replicas, replica, isLoading, select } = useSelectedReplica();
  return { replicas, replica, isLoading, select };
}
