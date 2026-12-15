import { vars } from '@ds/theme.css';
import { style } from '@vanilla-extract/css';

export const controls = style({
  display: 'flex',
  flexWrap: 'wrap',
  alignItems: 'flex-end',
  gap: vars.spacing.lg,
  marginBottom: vars.spacing.lg,
});

export const slider = style({ width: '220px' });
