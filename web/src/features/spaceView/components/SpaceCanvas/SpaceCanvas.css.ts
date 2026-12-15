import { vars } from '@ds/theme.css';
import { style } from '@vanilla-extract/css';
import { CANVAS_HEIGHT } from '../../constants';

export const canvas = style({
  display: 'block',
  width: '100%',
  height: `${CANVAS_HEIGHT}px`,
  background: vars.color.surface,
  border: `1px solid ${vars.color.line}`,
  cursor: 'grab',
  touchAction: 'none',
  selectors: {
    '&[data-panning="true"]': { cursor: 'move' },
  },
});

export const frame = style({ position: 'relative' });

export const toolbar = style({
  position: 'absolute',
  top: vars.spacing.sm,
  right: vars.spacing.sm,
  background: vars.color.surface,
});
