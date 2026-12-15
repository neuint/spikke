import type { Network } from '@domain/network';

export type NetworkTableProps = {
  networks: Network[];
  /** The network that is shown on the other pages. */
  selected?: Network;
  /** Called with the network that is picked. */
  onSelect: (network: Network) => void;
};
