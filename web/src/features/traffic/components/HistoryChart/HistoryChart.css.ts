import { vars } from '@ds/theme.css';
import { style } from '@vanilla-extract/css';

export const chart = style({
  display: 'flex',
  flexDirection: 'column',
  gap: vars.spacing.sm,
});

export const legend = style({
  display: 'flex',
  flexWrap: 'wrap',
  gap: vars.spacing.lg,
  fontVariantNumeric: 'tabular-nums',
});

export const incoming = style({ color: vars.color.primary });
export const outgoing = style({ color: vars.color.highlight });

export const plot = style({ width: '100%', height: 'auto', display: 'block' });
export const line = style({ fill: 'none', strokeWidth: 1.5, vectorEffect: 'non-scaling-stroke' });
export const lineIn = style({ stroke: vars.color.primary });
export const lineOut = style({ stroke: vars.color.highlight });
