import { SHOWN_DIMENSIONS, type Sizes } from '@domain/space';
import { Button, ButtonGroup, Slider, Text } from '@ds';
import type { FC } from 'react';
import { ViewMode } from '../../enums';
import type { SpaceViewState } from '../../store';
import * as styles from './ViewControls.css';

export type ViewControlsProps = {
  sizes: Sizes;
  view: SpaceViewState;
  onMode: (mode: ViewMode) => void;
  onAngle: (degrees: number) => void;
  onSlice: (hidden: number, value: number) => void;
};

/** How dimensions past the third are shown. Nothing to choose for 1 to 3 dimensions. */
export const ViewControls: FC<ViewControlsProps> = ({ sizes, view, onMode, onAngle, onSlice }) => {
  if (sizes.length <= SHOWN_DIMENSIONS) {
    return (
      <div className={styles.controls}>
        <Text variant="caption" type="secondary" typing={false}>
          {sizes.length} dimension{sizes.length === 1 ? '' : 's'}: drawn directly, nothing is
          hidden.
        </Text>
      </div>
    );
  }
  const hiddenSizes = sizes.slice(SHOWN_DIMENSIONS);
  return (
    <div className={styles.controls}>
      <ButtonGroup>
        <Button
          size="small"
          variant={view.mode === ViewMode.Turn ? 'solid' : 'bordered'}
          onClick={() => onMode(ViewMode.Turn)}>
          Project and turn
        </Button>
        <Button
          size="small"
          variant={view.mode === ViewMode.Slice ? 'solid' : 'bordered'}
          onClick={() => onMode(ViewMode.Slice)}>
          Slice
        </Button>
      </ButtonGroup>
      {view.mode === ViewMode.Turn ? (
        <Slider
          className={styles.slider}
          size="small"
          label="Turn, degrees"
          min={0}
          max={90}
          value={view.angleDegrees}
          onChange={onAngle}
        />
      ) : (
        hiddenSizes.map((size, hidden) => {
          const dimension = SHOWN_DIMENSIONS + hidden;
          const value = Math.min(view.slice[hidden] ?? 0, size - 1);
          return (
            <Slider
              key={dimension}
              className={styles.slider}
              type="highlight"
              size="small"
              label={`Dimension ${dimension}`}
              min={0}
              max={size - 1}
              value={value}
              onChange={next => onSlice(hidden, next)}
            />
          );
        })
      )}
    </div>
  );
};
