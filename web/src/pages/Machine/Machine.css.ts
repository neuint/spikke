import { vars } from '@ds/theme.css';
import { style } from '@vanilla-extract/css';

export const stack = style({
  display: 'flex',
  flexDirection: 'column',
  gap: vars.spacing.lg,
});

export const scroll = style({ overflowX: 'auto' });
