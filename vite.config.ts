import process from 'node:process'

import autoprefixer from 'autoprefixer'
import tailwind from 'tailwindcss'
import { defineConfig } from 'vite'

import { sharedAlias, sharedDefine, sharedPlugins } from './vite-shared'

const host = process.env.TAURI_DEV_HOST

// https://vitejs.dev/config/
export default defineConfig(async mode => ({
  plugins: sharedPlugins,
  css: {
    postcss: {
      plugins: [
        tailwind(),
        autoprefixer(),
      ],
    },
  },
  resolve: {
    alias: sharedAlias,
  },
  define: sharedDefine,
  build: {
    rollupOptions: {
      input: mode.command === 'build'
        ? {
            main: './index.html',
            popover: './popover.html',
            settings: './settings.html',
          }
        : undefined,
    },
  },
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: 'ws',
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell vite to ignore watching `src-tauri`
      ignored: [
        '**/src-tauri/**',
        '**/target/**',
      ],
    },
  },
}))
