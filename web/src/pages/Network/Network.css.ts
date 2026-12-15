import { vars } from '@ds/theme.css';
import { style } from '@vanilla-extract/css';

export const below = style({
  display: 'grid',
  gridTemplateColumns: 'minmax(0, 3fr) minmax(0, 2fr)',
  gap: vars.spacing.lg,
  marginTop: vars.spacing.md,
  alignItems: 'start',
});

export const display = style({ marginBottom: vars.spacing.lg });
