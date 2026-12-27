import { defineConfig } from 'vitest/config'

import { sharedAlias, sharedDefine, sharedPlugins } from './vite-shared'

export default defineConfig({
  plugins: sharedPlugins,
  resolve: {
    alias: sharedAlias,
  },
  define: sharedDefine,
  test: {
    environment: 'happy-dom',
    include: ['src/**/*.{test,spec}.{ts,tsx}'],
    coverage: {
      provider: 'v8',
      reporter: ['text', 'html'],
      include: ['src/**/*.{ts,tsx,vue}'],
      exclude: ['src/bindings.ts'],
      // Ratchet: measured baseline (Oct 2026) is ~10% lines; raise as
      // component tests are added.
      thresholds: {
        lines: 10,
        statements: 10,
        functions: 75,
        branches: 80,
      },
    },
  },
})
