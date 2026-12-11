import { defineConfig } from '@rsbuild/core';
import { pluginReact } from '@rsbuild/plugin-react';

// The documentation site. It builds into ../docs, the folder GitHub Pages serves. The output
// folder is never cleaned (the build script removes only ../docs/static), and every path is
// relative to the page ('auto'), because the site is served under /spikke/ and the architecture
// pages are one folder down.
const TITLES: Record<string, string> = {
  guide: 'spikke: the guide, from the command line down to the GPU words',
  'architecture/architecture-overview': 'spikke: the whole architecture, top to bottom',
  'architecture/spike-propagation-proposal':
    'spikke as a framework: architecture and model API (proposal)',
  'architecture/replication-and-quorum-proposal':
    'spikke: replicas, first result wins, and quorum (proposal)',
  'architecture/web-monitor-proposal':
    'spikke monitor: replicas, traffic, the network and its bytes (proposal)',
};

export default defineConfig({
  html: {
    template: './public/index.html',
    title: ({ entryName }) => TITLES[entryName] ?? 'spikke: documentation',
  },
  source: {
    entry: {
      index: './src/pages/Home/index.tsx',
      guide: './src/pages/Guide/index.tsx',
      'architecture/architecture-overview': './src/pages/Architecture/Overview/index.tsx',
      'architecture/spike-propagation-proposal': './src/pages/Architecture/Framework/index.tsx',
      'architecture/replication-and-quorum-proposal': './src/pages/Architecture/Replicas/index.tsx',
      'architecture/web-monitor-proposal': './src/pages/Architecture/Monitor/index.tsx',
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
