import { appendEvents, EMPTY_LOG, type EventLog } from '@domain/event';
import { useEffect, useState } from 'react';
import { useGetEventsQuery } from '../api/events.api';
import { EVENTS_POLLING_INTERVAL } from '../constants';

/**
 * The events of one run, collected from the answers: every request asks only for those after
 * the last one it has. Mount it anew (a `key`) for another replica.
 */
export function useEventLog(machine: string, replicaName: string): EventLog {
  const [log, setLog] = useState<EventLog>(EMPTY_LOG);
  const { data } = useGetEventsQuery(
    { machine, replicaName, after: log.next },
    { pollingInterval: EVENTS_POLLING_INTERVAL },
  );
  useEffect(() => {
    if (data) setLog(current => appendEvents(current, data));
  }, [data]);
  return log;
}
