import { vars } from '@ds/theme.css';
import { style, styleVariants } from '@vanilla-extract/css';

export const list = style({
  fontFamily: vars.font.mono,
  fontSize: vars.fontSize.body,
  overflowY: 'auto',
  overflowX: 'hidden',
  border: `1px solid ${vars.color.line}`,
  background: vars.color.surface,
  selectors: {
    '&:focus-visible': { outline: `1px dashed ${vars.color.primary}`, outlineOffset: '1px' },
  },
});

/** Stays in view while the area around it scrolls: the rows in it are the ones in view. */
export const window = style({
  position: 'sticky',
  top: 0,
  overflow: 'hidden',
});

export const row = style({
  display: 'flex',
  alignItems: 'center',
  gap: vars.spacing.lg,
  width: '100%',
  boxSizing: 'border-box',
  font: 'inherit',
  color: vars.color.ink,
  background: 'none',
  border: '1px solid transparent',
  padding: `0 ${vars.spacing.sm}`,
  textAlign: 'left',
  whiteSpace: 'nowrap',
  cursor: 'pointer',
  selectors: {
    '&[data-selected="true"]': { background: vars.color.primarySoft },
    '&:hover': { borderColor: vars.color.line },
    '&:disabled': { cursor: 'default' },
    '&:focus-visible': { outline: `1px dashed ${vars.color.primary}`, outlineOffset: '-2px' },
  },
});

export const index = style({ color: vars.color.inkSoft });

export const bytes = style({ display: 'inline-flex', gap: '4px', minWidth: '116px' });

const byteBase = {
  padding: '1px 4px',
  borderLeft: '2px solid transparent',
  transition: 'background 0.4s, color 0.4s',
  selectors: {
    // Where a record starts inside a word, since records and words don't line up.
    '&[data-starts="true"]': { borderLeftColor: vars.color.ink },
    '&[data-changed="true"]': {
      background: vars.color.danger,
      color: vars.color.background,
      transition: 'none',
    },
  },
};

export const byte = styleVariants({
  version: { ...byteBase, background: vars.color.warningSoft, color: vars.color.warning },
  to: { ...byteBase, background: vars.color.highlightSoft, color: vars.color.highlight },
  info: { ...byteBase, background: vars.color.primarySoft, color: vars.color.primary },
  value: { ...byteBase, background: vars.color.primarySoft, color: vars.color.primary },
});

export const value = style({
  color: vars.color.ink,
  selectors: { '&[data-changed="true"]': { color: vars.color.danger } },
});

export const about = style({
  color: vars.color.inkSoft,
  overflow: 'hidden',
  textOverflow: 'ellipsis',
});
