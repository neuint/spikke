import { Fallback, PageLayout } from '@core';
import { Alert, Card, Text } from '@ds';
import { MatrixView, SpaceCanvas, ViewControls } from '@features/spaceView';
import type { FC } from 'react';
import * as styles from './Network.css';
import { useNetworkPage } from './useNetworkPage';

/**
 * The whole network the chosen replica is a part of, in its space: every part that a reachable
 * machine holds, with the neurons nobody holds marked.
 */
export const Network: FC = () => {
  const page = useNetworkPage();
  if (!page.replica) {
    return (
      <PageLayout>
        <Fallback />
      </PageLayout>
    );
  }
  if (page.problem) {
    return (
      <PageLayout>
        <Alert type="warning" title={`${page.replica.name} can't be shown`}>
          {page.problem}
        </Alert>
      </PageLayout>
    );
  }
  return (
    <PageLayout>
      <Card title={page.title}>
        {page.incomplete && (
          <Alert type="warning" title="Part of this network can't be reached">
            {page.incomplete}
          </Alert>
        )}
        <ViewControls
          sizes={page.sizes}
          view={page.view}
          onMode={page.onMode}
          onAngle={page.onAngle}
          onSlice={page.onSlice}
        />
        <SpaceCanvas
          sizes={page.sizes}
          matrix={page.matrix}
          slice={page.slice}
          missing={page.missing}
          outputs={page.outputs}
          selected={page.view.selected}
          targets={page.targets}
          onSelect={page.onSelect}
        />
        <div className={styles.below}>
          <Text as="p" typing={false}>
            {page.note}
          </Text>
          <MatrixView matrix={page.matrix} dimensions={page.sizes.length} />
        </div>
      </Card>
    </PageLayout>
  );
};
