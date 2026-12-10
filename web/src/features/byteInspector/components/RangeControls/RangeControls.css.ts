import { vars } from '@ds/theme.css';
import { style } from '@vanilla-extract/css';

export const controls = style({
  display: 'flex',
  flexDirection: 'column',
  gap: vars.spacing.lg,
  marginBottom: vars.spacing.lg,
});

export const range = style({
  display: 'flex',
  flexWrap: 'wrap',
  alignItems: 'flex-end',
  gap: vars.spacing.lg,
});

export const number = style({ width: '140px' });
