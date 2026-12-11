import { formatEventTime, type RunEvent } from '@domain/event';
import { Badge, Table, type TableColumn, Text } from '@ds';
import type { FC } from 'react';
import { KIND_LABELS, KIND_TONES, SHOWN_EVENTS } from '../../constants';
import { useEventLog } from '../../hooks/useEventLog';
import * as styles from './EventList.css';

export type EventListProps = {
  /** The machine that holds the replica. */
  machine: string;
  replicaName: string;
};

const COLUMNS: TableColumn<RunEvent>[] = [
  {
    key: 'at',
    title: 'When',
    render: event => <span className={styles.time}>{formatEventTime(event.atMs)}</span>,
  },
  { key: 'tick', title: 'Tick', align: 'right', render: event => event.tick },
  {
    key: 'kind',
    title: 'Kind',
    render: event => (
      <Badge type={KIND_TONES[event.kind] ?? 'secondary'}>
        {KIND_LABELS[event.kind] ?? event.kind}
      </Badge>
    ),
  },
  { key: 'text', title: 'What happened' },
];

/** What happened in the run that holds a file, newest first. */
export const EventList: FC<EventListProps> = ({ machine, replicaName }) => {
  const { events } = useEventLog(machine, replicaName);
  if (events.length === 0) {
    return (
      <Text variant="caption" type="secondary" typing={false}>
        No events: nothing runs this file, or nothing happened yet.
      </Text>
    );
  }
  const shown = events.slice(-SHOWN_EVENTS).reverse();
  return <Table columns={COLUMNS} data={shown} rowKey={event => String(event.number)} />;
};
