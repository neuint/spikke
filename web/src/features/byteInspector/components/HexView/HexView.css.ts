import { vars } from '@ds/theme.css';
import { style, styleVariants } from '@vanilla-extract/css';

export const view = style({
  fontFamily: vars.font.mono,
  fontSize: vars.fontSize.body,
  maxHeight: '460px',
  overflow: 'auto',
  border: `1px solid ${vars.color.line}`,
  padding: vars.spacing.sm,
  background: vars.color.surface,
  display: 'flex',
  flexDirection: 'column',
  gap: '2px',
});

export const row = style({
  font: 'inherit',
  color: vars.color.ink,
  background: 'none',
  border: '1px solid transparent',
  padding: '2px 4px',
  textAlign: 'left',
  whiteSpace: 'nowrap',
  cursor: 'pointer',
  selectors: {
    '&[data-selected="true"]': { borderColor: vars.color.primary },
    '&:focus-visible': { outline: `1px dashed ${vars.color.primary}`, outlineOffset: '1px' },
  },
});

export const address = style({
  color: vars.color.inkSoft,
  marginRight: vars.spacing.md,
});

const field = { padding: '2px 4px', marginRight: '4px' };

export const fieldKind = styleVariants({
  version: { ...field, background: vars.color.warningSoft, color: vars.color.warning },
  to: { ...field, background: vars.color.highlightSoft, color: vars.color.highlight },
  info: { ...field, background: vars.color.primarySoft, color: vars.color.primary },
  value: { ...field, background: vars.color.primarySoft, color: vars.color.primary },
});
