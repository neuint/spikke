import { Fallback, PageLayout } from '@core';
import { Alert, Card } from '@ds';
import { HexView, RangeControls, RecordDetail } from '@features/byteInspector';
import type { FC } from 'react';
import * as styles from './Bytes.css';
import { useBytesPage } from './useBytesPage';

/** Any range of neurons, synapses, inboxes and outputs of the chosen replica, as bytes. */
export const Bytes: FC = () => {
  const page = useBytesPage();
  if (!page.replica) {
    return (
      <PageLayout>
        <Fallback />
      </PageLayout>
    );
  }
  return (
    <PageLayout>
      <Card title={`${page.title} · ${page.records.length} records × ${page.size} bytes`}>
        <RangeControls
          section={page.section}
          first={page.first}
          count={page.count}
          onSection={page.onSection}
          onRange={page.onRange}
        />
        {page.problem && (
          <Alert type="warning" title="Nothing to show">
            {page.problem}
          </Alert>
        )}
        <div className={styles.grid}>
          <HexView
            records={page.records}
            first={page.first}
            fields={page.fields}
            selected={page.selected}
            onSelect={page.onSelect}
          />
          <RecordDetail rows={page.rows} onOpenNeuron={page.onOpenNeuron} />
        </div>
      </Card>
    </PageLayout>
  );
};
