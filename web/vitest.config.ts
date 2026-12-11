import path from 'node:path';
import { vanillaExtractPlugin } from '@vanilla-extract/vite-plugin';
import { defineConfig } from 'vitest/config';

const source = (folder: string) => path.resolve(import.meta.dirname, 'src', folder);

export default defineConfig({
  plugins: [vanillaExtractPlugin()],
  test: {
    globals: true,
    // Tests run on the generated example data, never against a monitor.
    env: { PUBLIC_MONITOR_URL: 'mock' },
    environment: 'jsdom',
    setupFiles: './vitest.setup.ts',
    include: ['src/**/*.{test,spec}.{ts,tsx}'],
    // The library's components import their own CSS, which only the bundler can load.
    server: { deps: { inline: ['@neuint/system-ui'] } },
  },
  resolve: {
    alias: {
      '@ds': source('designSystem'),
      '@core': source('core'),
      '@pages': source('pages'),
      '@domain': source('domain'),
      '@features': source('features'),
      '@shared': source('shared'),
      '@testing': source('testing'),
    },
  },
});
