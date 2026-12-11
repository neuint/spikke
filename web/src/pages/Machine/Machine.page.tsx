import { Fallback, PageLayout } from '@core';
import { replicaKey } from '@domain/replica';
import { Card } from '@ds';
import { EventList } from '@features/events';
import { MachineTable } from '@features/listMachines';
import { NetworkTable, ReplicaTable } from '@features/listReplicas';
import { HistoryChart, PeerTable, TrafficCell } from '@features/traffic';
import type { FC } from 'react';
import * as styles from './Machine.css';
import { useMachinePage } from './useMachinePage';

/**
 * Every machine this monitor reaches, the networks their parts make up, and every replica and
 * file on them with what goes in and out; for the chosen one its peers, its traffic by the
 * minute and what happened in its run.
 */
export const Machine: FC = () => {
  const { replicas, networks, replica, network, isLoading, select, selectNetwork } =
    useMachinePage();
  return (
    <PageLayout>
      <div className={styles.stack}>
        <Card title="Machines">
          <div className={styles.scroll}>
            <MachineTable />
          </div>
        </Card>
        <Card title="Networks" type="highlight">
          {isLoading ? (
            <Fallback />
          ) : (
            <div className={styles.scroll}>
              <NetworkTable networks={networks} selected={network} onSelect={selectNetwork} />
            </div>
          )}
        </Card>
        <Card title="Replicas and files on every machine">
          {isLoading ? (
            <Fallback />
          ) : (
            <div className={styles.scroll}>
              <ReplicaTable
                replicas={replicas}
                selectedKey={replica && replicaKey(replica)}
                onSelect={select}
                renderTraffic={row =>
                  row.running ? <TrafficCell machine={row.machine} replicaName={row.name} /> : '—'
                }
              />
            </div>
          )}
        </Card>
        {replica && (
          <Card title={`Peers of ${replica.name}`} type="highlight">
            <div className={styles.scroll}>
              <PeerTable machine={replica.machine} replicaName={replica.name} />
            </div>
          </Card>
        )}
        {replica && (
          <Card title={`Traffic of ${replica.name} by the minute`}>
            <HistoryChart machine={replica.machine} replicaName={replica.name} />
          </Card>
        )}
        {replica && (
          <Card title={`Events of ${replica.name}`}>
            <div className={styles.scroll}>
              {/* A log belongs to one run: another replica starts its own. */}
              <EventList
                key={replicaKey(replica)}
                machine={replica.machine}
                replicaName={replica.name}
              />
            </div>
          </Card>
        )}
      </div>
    </PageLayout>
  );
};
