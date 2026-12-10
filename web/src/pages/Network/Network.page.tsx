import { Fallback, PageLayout } from '@core';
import { Card, Text } from '@ds';
import { MatrixView, SpaceCanvas, ViewControls } from '@features/spaceView';
import type { FC } from 'react';
import * as styles from './Network.css';
import { useNetworkPage } from './useNetworkPage';

/** The neurons of the chosen replica in their space. */
export const Network: FC = () => {
  const page = useNetworkPage();
  if (!page.replica) {
    return (
      <PageLayout>
        <Fallback />
      </PageLayout>
    );
  }
  return (
    <PageLayout>
      <Card title={`${page.replica.name} · ${page.sizes.join(' × ')} space`}>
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
