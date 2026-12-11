import { lastSample, sparklinePoints } from '@domain/traffic';
import { formatRate } from '@shared/utils';
import clsx from 'clsx';
import type { FC } from 'react';
import { useGetTrafficQuery } from '../../api/traffic.api';
import { SPARKLINE_HEIGHT, SPARKLINE_WIDTH, TRAFFIC_POLLING_INTERVAL } from '../../constants';
import * as styles from './TrafficCell.css';

export type TrafficCellProps = {
  /** The machine that holds the replica. */
  machine: string;
  replicaName: string;
};

/** In and out rates of one replica with the last 30 seconds as two lines. */
export const TrafficCell: FC<TrafficCellProps> = ({ machine, replicaName }) => {
  const { data } = useGetTrafficQuery(
    { machine, replicaName },
    { pollingInterval: TRAFFIC_POLLING_INTERVAL },
  );
  const samples = data?.samples ?? [];
  const last = lastSample(samples);
  if (!last) return null;
  const inbound = samples.map(sample => sample.inBytes);
  const outbound = samples.map(sample => sample.outBytes);
  const max = Math.max(1, ...inbound, ...outbound);
  return (
    <span className={styles.cell}>
      <span className={styles.incoming}>↓ {formatRate(last.inBytes)}</span>
      <span className={styles.outgoing}>↑ {formatRate(last.outBytes)}</span>
      <svg
        width={SPARKLINE_WIDTH}
        height={SPARKLINE_HEIGHT}
        role="img"
        aria-label={`Traffic of ${replicaName}, last 30 seconds`}>
        <polyline
          className={clsx(styles.line, styles.lineIn)}
          points={sparklinePoints([...inbound, max], SPARKLINE_WIDTH, SPARKLINE_HEIGHT)}
        />
        <polyline
          className={clsx(styles.line, styles.lineOut)}
          points={sparklinePoints([...outbound, max], SPARKLINE_WIDTH, SPARKLINE_HEIGHT)}
        />
      </svg>
    </span>
  );
};
