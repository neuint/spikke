import { Fallback, PageLayout } from '@core';
import { Card } from '@ds';
import { ReplicaTable } from '@features/listReplicas';
import { PeerTable, TrafficCell } from '@features/traffic';
import type { FC } from 'react';
import * as styles from './Machine.css';
import { useMachinePage } from './useMachinePage';

/** Every replica and file on this machine, with what goes in and out. */
export const Machine: FC = () => {
  const { replicas, replica, isLoading, select } = useMachinePage();
  return (
    <PageLayout>
      <div className={styles.stack}>
        <Card title="Replicas on this machine">
          {isLoading ? (
            <Fallback />
          ) : (
            <div className={styles.scroll}>
              <ReplicaTable
                replicas={replicas}
                selectedName={replica?.name}
                onSelect={select}
                renderTraffic={row => (row.running ? <TrafficCell replicaName={row.name} /> : '—')}
              />
            </div>
          )}
        </Card>
        {replica && (
          <Card title={`Peers of ${replica.name}`} type="highlight">
            <div className={styles.scroll}>
              <PeerTable replicaName={replica.name} />
            </div>
          </Card>
        )}
      </div>
    </PageLayout>
  );
};
