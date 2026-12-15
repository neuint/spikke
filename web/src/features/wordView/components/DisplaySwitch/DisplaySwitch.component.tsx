import { Button, ButtonGroup } from '@ds';
import type { FC } from 'react';
import { Display } from '../../enums';

export type DisplaySwitchProps = {
  display: Display;
  onDisplay: (display: Display) => void;
};

/** The two ways to look at a network: drawn in its space, or as the words that hold it. */
export const DisplaySwitch: FC<DisplaySwitchProps> = ({ display, onDisplay }) => (
  <ButtonGroup>
    <Button
      size="small"
      variant={display === Display.Space ? 'solid' : 'bordered'}
      onClick={() => onDisplay(Display.Space)}>
      In its space
    </Button>
    <Button
      size="small"
      variant={display === Display.Words ? 'solid' : 'bordered'}
      onClick={() => onDisplay(Display.Words)}>
      As words
    </Button>
  </ButtonGroup>
);
