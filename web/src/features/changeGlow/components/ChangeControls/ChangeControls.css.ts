import { vars } from '@ds/theme.css';
import { style } from '@vanilla-extract/css';

export const controls = style({
  display: 'flex',
  flexDirection: 'column',
  gap: vars.spacing.sm,
  marginBottom: vars.spacing.lg,
});

export const row = style({
  display: 'flex',
  flexWrap: 'wrap',
  alignItems: 'center',
  gap: vars.spacing.md,
});

export const label = style({ minWidth: '120px' });

export const status = style({ color: vars.color.inkSoft });
