import { Fallback, PageLayout } from '@core';
import { Alert, Card, Text } from '@ds';
import { ChangeControls } from '@features/changeGlow';
import { MatrixView, SpaceCanvas, ViewControls } from '@features/spaceView';
import { Display, DisplaySwitch, WordControls, WordList } from '@features/wordView';
import type { FC } from 'react';
import * as styles from './Network.css';
import { useNetworkPage } from './useNetworkPage';

/**
 * The whole network the chosen replica is a part of, in its space: every part that a reachable
 * machine holds, with the neurons nobody holds marked; or one section of it as the 32-bit words
 * the GPU holds it in, with the bytes that change marked.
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
        <div className={styles.display}>
          <DisplaySwitch display={page.display} onDisplay={page.onDisplay} />
        </div>
        {page.display === Display.Words ? (
          <>
            <WordControls
              section={page.section}
              neurons={page.neurons}
              onSection={page.onSection}
              onNeuron={page.onNeuron}
            />
            <WordList
              total={page.totalWords}
              wordAt={page.wordAt}
              describe={page.describeWord}
              isSelected={page.isWordSelected}
              anchor={page.anchor}
              onFirst={page.onFirstWord}
              onSelect={page.onWord}
            />
            <div className={styles.below}>
              <Text as="p" typing={false}>
                {page.wordNote}
              </Text>
              <Text as="p" typing={false}>
                {page.view.selected === null ? 'Click a word to select its neuron.' : page.note}
              </Text>
            </div>
          </>
        ) : (
          <>
            <ChangeControls
              state={page.changeGlow}
              status={page.changeStatus}
              onNeuronByte={page.onNeuronByte}
              onSynapseByte={page.onSynapseByte}
              onNeuronBytes={page.onNeuronBytes}
              onSynapseBytes={page.onSynapseBytes}
              onTo={page.onTo}
            />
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
              moments={page.moments}
              onNeuronsInView={page.onNeuronsInView}
            />
            <div className={styles.below}>
              <Text as="p" typing={false}>
                {page.note}
              </Text>
              <MatrixView matrix={page.matrix} dimensions={page.sizes.length} />
            </div>
          </>
        )}
      </Card>
    </PageLayout>
  );
};
