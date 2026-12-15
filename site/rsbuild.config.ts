import { readFileSync } from 'node:fs';
import { defineConfig } from '@rsbuild/core';
import { pluginReact } from '@rsbuild/plugin-react';
import { CATALOGUE } from './src/pages/Coverage/catalogue';
import { linesOf } from './src/pages/Coverage/source';

// The documentation site: the guide, built as index.html, and the coverage page of the end-to-end
// tests, coverage.html, into ../docs, the folder GitHub Pages serves. The output folder is never
// cleaned (the build script removes only ../docs/static), and every path is relative to the page
// ('auto'), because the site is served under /spikke/.
const PAGES: Record<string, { title: string; description: string }> = {
  index: {
    title: 'spikke: the guide, from the command line down to the GPU words',
    description:
      'spikke creates and processes node/edge graphs larger than GPU memory and RAM, on WebGPU from Rust.',
  },
  coverage: {
    title: 'spikke: what the end-to-end tests cover',
    description:
      'Every end-to-end test of the spikke binary: what it sets up and asserts, the tiers it runs in, whether replicas vote, and the gaps.',
  },
};

// The coverage page links every test to its line in cli.rs. The lines are found here, so the page
// carries them and not the file; a case of the catalogue that has none fails the build, naming it,
// so a link never goes stale.
const cli = readFileSync(new URL('../rust/tests/cli.rs', import.meta.url), 'utf8');
const lines = linesOf(
  cli,
  CATALOGUE.map(test => test.name),
);

export default defineConfig({
  html: {
    template: './public/index.html',
    title: ({ entryName }) => PAGES[entryName].title,
    meta: ({ entryName }) => ({ description: PAGES[entryName].description }),
  },
  source: {
    entry: {
      index: './src/pages/Guide/index.tsx',
      coverage: './src/pages/Coverage/index.tsx',
    },
    define: { TEST_LINES: JSON.stringify(lines) },
  },
  output: {
    assetPrefix: 'auto',
    cleanDistPath: false,
    distPath: { root: '../docs' },
    legalComments: 'none',
  },
  plugins: [pluginReact()],
});
