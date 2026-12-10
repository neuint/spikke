import { createGlobalTheme, globalStyle } from '@vanilla-extract/css';
import { colors, fontSizes, fonts, spacing } from './tokens';

export const vars = createGlobalTheme(':root', {
  color: colors,
  spacing,
  font: fonts,
  fontSize: fontSizes,
});

// @neuint/system-ui 0.0.2 renders the panel of Tabs, with its padding, even when no item has
// content. The app uses Tabs as switches without content, so an empty panel takes no space.
globalStyle('[role="tabpanel"]:empty', { display: 'none' });
