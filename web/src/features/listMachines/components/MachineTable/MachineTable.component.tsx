import type { Machine } from '@domain/network';
import { Badge, Table, type TableColumn } from '@ds';
import type { FC } from 'react';
import { useGetMachinesQuery } from '../../api/machines.api';
import { MACHINES_POLLING_INTERVAL } from '../../constants';

/** A key in short: its start and end are enough to compare it with the one a peer printed. */
function shortKey(key: string): string {
  return key.length > 24 ? `${key.slice(0, 16)}…${key.slice(-6)}` : key || '—';
}

const COLUMNS: TableColumn<Machine>[] = [
  { key: 'name', title: 'Machine' },
  {
    key: 'address',
    title: 'Address',
    render: machine => (machine.local ? 'this machine' : machine.address),
  },
  {
    key: 'key',
    title: 'Key',
    render: machine => <span title={machine.key}>{shortKey(machine.key)}</span>,
  },
  {
    key: 'state',
    title: 'Link',
    render: machine =>
      machine.reachable ? (
        <Badge type={machine.local ? 'secondary' : 'primary'} live={!machine.local}>
          {machine.local ? 'asked directly' : 'answers'}
        </Badge>
      ) : (
        <Badge type="danger" title={machine.error ?? undefined}>
          {machine.error ?? 'does not answer'}
        </Badge>
      ),
  },
];

/** The machine whose monitor is asked and its peers, with whether each answers. */
export const MachineTable: FC = () => {
  const { data: machines = [] } = useGetMachinesQuery(undefined, {
    pollingInterval: MACHINES_POLLING_INTERVAL,
  });
  return <Table columns={COLUMNS} data={machines} rowKey={machine => machine.name} />;
};
