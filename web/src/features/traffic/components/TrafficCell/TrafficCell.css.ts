import { vars } from '@ds/theme.css';
import { style } from '@vanilla-extract/css';

export const cell = style({
  display: 'flex',
  alignItems: 'center',
  gap: vars.spacing.md,
  fontVariantNumeric: 'tabular-nums',
  whiteSpace: 'nowrap',
});

export const incoming = style({ color: vars.color.primary });
export const outgoing = style({ color: vars.color.highlight });

export const line = style({ fill: 'none', strokeWidth: 1.5 });
export const lineIn = style({ stroke: vars.color.primary });
export const lineOut = style({ stroke: vars.color.highlight });
