import type { PeerTraffic } from '@domain/traffic';
import { Table, type TableColumn, Text } from '@ds';
import { formatRate } from '@shared/utils';
import type { FC } from 'react';
import { useGetTrafficQuery } from '../../api/traffic.api';
import { TRAFFIC_POLLING_INTERVAL } from '../../constants';

export type PeerTableProps = {
  /** The machine that holds the replica. */
  machine: string;
  replicaName: string;
};

const COLUMNS: TableColumn<PeerTraffic>[] = [
  { key: 'name', title: 'Peer' },
  { key: 'where', title: 'Where' },
  { key: 'in', title: 'In', align: 'right', render: peer => formatRate(peer.inBytes) },
  { key: 'out', title: 'Out', align: 'right', render: peer => formatRate(peer.outBytes) },
  {
    key: 'lastHeard',
    title: 'Last heard',
    align: 'right',
    render: peer =>
      peer.lastHeardMs === null ? 'never' : `${(peer.lastHeardMs / 1000).toFixed(2)} s ago`,
  },
];

/** What one replica exchanges with each of its peers. */
export const PeerTable: FC<PeerTableProps> = ({ machine, replicaName }) => {
  const { data } = useGetTrafficQuery(
    { machine, replicaName },
    { pollingInterval: TRAFFIC_POLLING_INTERVAL },
  );
  const peers = data?.peers ?? [];
  if (peers.length === 0) {
    return (
      <Text variant="caption" type="secondary" typing={false}>
        No traffic: this file is not held by a running replica.
      </Text>
    );
  }
  return <Table columns={COLUMNS} data={peers} rowKey={peer => peer.name} type="highlight" />;
};
