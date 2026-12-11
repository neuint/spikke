import type { Network } from '@domain/network';
import { replicaKey } from '@domain/replica';
import { useSelectedReplica } from '@features/listReplicas';

export function useMachinePage() {
  const { replicas, networks, replica, network, isLoading, select } = useSelectedReplica();
  return {
    replicas,
    networks,
    replica,
    network,
    isLoading,
    select,
    // Picking a network picks its first part: the other pages show the network of that part.
    selectNetwork: (picked: Network) => {
      const first = picked.parts[0];
      if (first) select(replicaKey(first));
    },
  };
}
