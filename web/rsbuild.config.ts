import { defineConfig } from '@rsbuild/core';
import { pluginReact } from '@rsbuild/plugin-react';
import { VanillaExtractPlugin } from '@vanilla-extract/webpack-plugin';

export default defineConfig({
  html: {
    template: './public/index.html',
    title: 'spikke monitor',
  },
  source: {
    entry: {
      index: './src/app/components/App/App.components.tsx',
    },
  },
  resolve: {
    alias: {
      '@ds': './src/designSystem',
      '@core': './src/core',
      '@pages': './src/pages',
      '@domain': './src/domain',
      '@features': './src/features',
      '@shared': './src/shared',
      '@testing': './src/testing',
    },
  },
  output: {
    distPath: {
      root: 'build',
    },
  },
  plugins: [
    pluginReact({
      reactRefreshOptions: {
        exclude: [/\.css\.ts$/, /\.css\.ts\.vanilla\.css$/],
      },
    }),
  ],
  tools: {
    rspack: {
      plugins: [new VanillaExtractPlugin()],
    },
  },
});
