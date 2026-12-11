import { formatMinutes, historyTotals, sparklinePoints } from '@domain/traffic';
import { Text } from '@ds';
import { formatBytes } from '@shared/utils';
import clsx from 'clsx';
import type { FC } from 'react';
import { useGetTrafficHistoryQuery } from '../../api/traffic.api';
import { HISTORY_HEIGHT, HISTORY_POLLING_INTERVAL, HISTORY_WIDTH } from '../../constants';
import * as styles from './HistoryChart.css';

export type HistoryChartProps = {
  /** The machine that holds the replica. */
  machine: string;
  replicaName: string;
};

/**
 * What the replicas that ran a file received and sent in each minute, a day at most: of the run
 * under way, and of the runs before it on this machine.
 */
export const HistoryChart: FC<HistoryChartProps> = ({ machine, replicaName }) => {
  const { data } = useGetTrafficHistoryQuery(
    { machine, replicaName },
    { pollingInterval: HISTORY_POLLING_INTERVAL },
  );
  const minutes = data?.minutes ?? [];
  if (minutes.length === 0) {
    return (
      <Text variant="caption" type="secondary" typing={false}>
        No history yet: it has a point for every whole minute since a replica that ran this file
        first exchanged anything, for a day.
      </Text>
    );
  }
  const inbound = minutes.map(minute => minute.inBytes);
  const outbound = minutes.map(minute => minute.outBytes);
  const max = Math.max(1, ...inbound, ...outbound);
  const totals = historyTotals(minutes);
  // One point more than the series, at the largest value: both lines share a scale.
  const points = (values: number[]) =>
    sparklinePoints([...values, max], HISTORY_WIDTH * (1 + 1 / values.length), HISTORY_HEIGHT);
  return (
    <div className={styles.chart}>
      <div className={styles.legend}>
        <span>The last {formatMinutes(minutes.length)}, a point a minute</span>
        <span className={styles.incoming}>↓ {formatBytes(totals.inBytes)} in</span>
        <span className={styles.outgoing}>↑ {formatBytes(totals.outBytes)} out</span>
        <span>most in a minute: {formatBytes(max)}</span>
      </div>
      <svg
        className={styles.plot}
        viewBox={`0 0 ${HISTORY_WIDTH} ${HISTORY_HEIGHT}`}
        preserveAspectRatio="none"
        role="img"
        aria-label={`Traffic of ${replicaName}, the last ${formatMinutes(minutes.length)}`}>
        <polyline className={clsx(styles.line, styles.lineIn)} points={points(inbound)} />
        <polyline className={clsx(styles.line, styles.lineOut)} points={points(outbound)} />
      </svg>
    </div>
  );
};
