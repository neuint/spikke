import { vars } from '@ds/theme.css';
import { style } from '@vanilla-extract/css';

export const layout = style({
  maxWidth: '1180px',
  margin: '0 auto',
  padding: `${vars.spacing.xl} ${vars.spacing.xl} ${vars.spacing.xxl}`,
});

export const header = style({
  display: 'flex',
  flexDirection: 'column',
  gap: vars.spacing.md,
  marginBottom: vars.spacing.xl,
});

export const titleRow = style({
  display: 'flex',
  alignItems: 'center',
  gap: vars.spacing.lg,
  flexWrap: 'wrap',
});

export const notice = style({
  marginLeft: 'auto',
});
