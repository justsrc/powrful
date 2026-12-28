import { defineConfig } from 'bumpp'

export default defineConfig({
  files: [
    'package.json',
    'src-tauri/tauri.conf.json',
    'src-tauri/Cargo.toml',
    'crates/powrful-core/Cargo.toml',
  ],
  execute: 'cargo update powrful powrful-core',
  sign: true,
  push: false,
})
