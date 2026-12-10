import { vars } from '@ds/theme.css';
import { style } from '@vanilla-extract/css';

export const grid = style({
  display: 'grid',
  gridTemplateColumns: 'minmax(0, 3fr) minmax(0, 2fr)',
  gap: vars.spacing.lg,
  alignItems: 'start',
  '@media': {
    '(max-width: 820px)': { gridTemplateColumns: '1fr' },
  },
});
