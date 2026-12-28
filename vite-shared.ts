import type { PluginOption } from 'vite'
import { execSync } from 'node:child_process'

import { fileURLToPath, URL } from 'node:url'
import vueI18nPlugin from '@intlify/unplugin-vue-i18n/vite'
import tailwindcss from '@tailwindcss/vite'
import vue from '@vitejs/plugin-vue'
import vueJsx from '@vitejs/plugin-vue-jsx'
import { format } from 'date-fns'
import autoImport from 'unplugin-auto-import/vite'
import components from 'unplugin-vue-components/vite'

const commitHash = execSync('git rev-parse HEAD').toString().trim()

// Shared between vite.config.ts (build/dev) and vitest.config.ts (tests) so
// components and composables using auto-imports can be unit tested.
export const sharedPlugins: PluginOption[] = [
  tailwindcss(),
  vue(),
  vueJsx(),
  vueI18nPlugin({
    include: [
      'locales/**',
    ],
  }),
  autoImport({
    imports: [
      'vue',
      'pinia',
      '@vueuse/core',
      'vue-router',
    ],
    dirsScanOptions: {
      types: true,
    },
    defaultExportByFilename: true,
    dirs: [
      'src/composables/**',
      'src/components/**',
      'src/stores/**',
    ],
    dts: '.auto-imports/auto-imports.d.ts',
  }),
  components({
    dts: '.auto-imports/components.d.ts',
  }),
]

export const sharedDefine = {
  __BUILD_DATE__: JSON.stringify(format(new Date(), 'yyyy-MM-dd')),
  __COMMIT_HASH__: JSON.stringify(commitHash),
}

export const sharedAlias = {
  '@': fileURLToPath(new URL('./src', import.meta.url)),
}
