import { defineConfig } from '@rsbuild/core';
import { pluginReact } from '@rsbuild/plugin-react';

// The documentation site: one page, the guide, built as index.html into ../docs, the folder
// GitHub Pages serves. The output folder is never cleaned (the build script removes only
// ../docs/static), and every path is relative to the page ('auto'), because the site is served
// under /spikke/.
export default defineConfig({
  html: {
    template: './public/index.html',
    title: 'spikke: the guide, from the command line down to the GPU words',
  },
  source: {
    entry: {
      index: './src/pages/Guide/index.tsx',
    },
  },
  output: {
    assetPrefix: 'auto',
    cleanDistPath: false,
    distPath: { root: '../docs' },
    legalComments: 'none',
  },
  plugins: [pluginReact()],
});
