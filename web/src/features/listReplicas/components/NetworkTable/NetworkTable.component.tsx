import { type Network, shortNetworkId } from '@domain/network';
import { Badge, Table, type TableColumn } from '@ds';
import type { FC } from 'react';
import type { NetworkTableProps } from './NetworkTable.props';

/** The machines that hold parts of `network`, each once, in the order of the parts. */
function machinesOf(network: Network): string {
  return [...new Set(network.parts.map(part => part.machine))].join(', ');
}

const COLUMNS: TableColumn<Network>[] = [
  { key: 'id', title: 'Network', render: network => shortNetworkId(network.id) },
  { key: 'space', title: 'Space', render: network => network.sizes.join(' × ') },
  {
    key: 'neurons',
    title: 'Neurons',
    align: 'right',
    render: network => network.nodeCount.toLocaleString('en'),
  },
  { key: 'machines', title: 'Held by', render: machinesOf },
  {
    key: 'shards',
    title: 'Shards',
    render: network =>
      network.missing.length === 0 ? (
        <Badge type="primary">
          {network.shardCount === 1 ? 'whole' : `all ${network.shardCount}`}
        </Badge>
      ) : (
        <Badge
          type="warning"
          title={`No reachable machine holds shard ${network.missing.join(', ')}`}>
          {`${network.parts.length} of ${network.shardCount} · missing ${network.missing.join(', ')}`}
        </Badge>
      ),
  },
];

const keyOf = (network: Network) =>
  [network.id, network.sizes.join('x'), network.edgesPerNode, network.shardCount].join('/');

/** Every network, put together from the parts that reachable machines hold. */
export const NetworkTable: FC<NetworkTableProps> = ({ networks, selected, onSelect }) => (
  <Table
    columns={COLUMNS}
    data={networks}
    rowKey={keyOf}
    selectedKey={selected && keyOf(selected)}
    onRowClick={onSelect}
    type="highlight"
  />
);
