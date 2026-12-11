import { vars } from '@ds/theme.css';
import { style } from '@vanilla-extract/css';

export const controls = style({
  display: 'flex',
  flexWrap: 'wrap',
  alignItems: 'flex-end',
  justifyContent: 'space-between',
  gap: vars.spacing.lg,
  marginBottom: vars.spacing.lg,
});

export const jump = style({
  display: 'flex',
  alignItems: 'flex-end',
  gap: vars.spacing.md,
});

export const number = style({ width: '140px' });
