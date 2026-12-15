import { vars } from '@ds/theme.css';
import { globalStyle } from '@vanilla-extract/css';

globalStyle('*', { boxSizing: 'border-box' });

globalStyle(':root', { colorScheme: 'dark' });

globalStyle('body', {
  margin: 0,
  background: vars.color.background,
  color: vars.color.ink,
  fontFamily: vars.font.mono,
  fontSize: vars.fontSize.body,
  lineHeight: 1.5,
});
