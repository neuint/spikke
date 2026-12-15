import { shortNetworkId } from '@domain/network';
import { type Replica, ReplicaState, replicaKey, replicaStateLabel } from '@domain/replica';
import { Badge, Table, type TableColumn } from '@ds';
import type { FC } from 'react';
import type { ReplicaTableProps } from './ReplicaTable.props';

export const ReplicaTable: FC<ReplicaTableProps> = ({
  replicas,
  selectedKey,
  onSelect,
  renderTraffic,
}) => {
  const columns: TableColumn<Replica>[] = [
    { key: 'name', title: 'Replica' },
    { key: 'machine', title: 'Machine' },
    { key: 'file', title: 'File' },
    {
      key: 'part',
      title: 'Network · shard',
      render: replica =>
        replica.shardCount > 0
          ? `${shortNetworkId(replica.network)} · ${replica.shard} of ${replica.shardCount}`
          : '—',
    },
    { key: 'space', title: 'Space', render: replica => replica.sizes.join(' × ') || '—' },
    {
      key: 'tier',
      title: 'Tier · adapter',
      render: replica => (replica.running ? `${replica.tier} · ${replica.adapter}` : '—'),
    },
    {
      key: 'tick',
      title: 'Tick',
      align: 'right',
      render: replica => replica.tick.toLocaleString('en'),
    },
    {
      key: 'state',
      title: 'State',
      render: replica =>
        replica.error ? (
          <Badge type="danger" title={replica.error}>
            {replica.error}
          </Badge>
        ) : (
          <Badge
            type={replica.state === ReplicaState.NotRunning ? 'secondary' : 'primary'}
            live={replica.running}>
            {replicaStateLabel(replica.state)}
          </Badge>
        ),
    },
    { key: 'traffic', title: 'Traffic', render: replica => renderTraffic?.(replica) ?? null },
  ];
  return (
    <Table
      columns={columns}
      data={replicas}
      rowKey={replicaKey}
      selectedKey={selectedKey}
      onRowClick={replica => onSelect(replicaKey(replica))}
    />
  );
};
