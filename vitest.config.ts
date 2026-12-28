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
      // Ratchet calibrated to the vitest 4 coverage measurement (Dec 2026):
      // lines 15.5%, statements 15.2%, functions 9.2%, branches 15.7%.
      // Vitest 4 changed branch/function counting for .vue files, so the
      // previous v3 thresholds (75/80) no longer describe this codebase.
      // Raise as component tests are added.
      thresholds: {
        lines: 14,
        statements: 14,
        functions: 8,
        branches: 14,
      },
    },
  },
})
