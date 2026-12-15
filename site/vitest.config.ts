import { defineConfig } from 'vitest/config';

export default defineConfig({
  test: {
    globals: true,
    include: ['src/**/*.test.ts'],
    // The design system imports its CSS; let Vite load it, for tests that draw with it.
    server: { deps: { inline: ['@neuint/system-ui'] } },
  },
});
