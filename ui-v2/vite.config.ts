import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from 'tailwindcss'
import autoprefixer from 'autoprefixer'
import { fileURLToPath } from 'node:url'
import path from 'node:path'

/**
 * ClipMaster UI v2 (Fluent redesign) — standalone Vite entry.
 *
 * - `root` is this folder, so `ui-v2/index.html` is the entry point.
 * - Business logic (store / api bridge / i18n / types / search utils) is reused
 *   from the original `src/` folder through the `@shared` alias, so the
 *   original UI keeps working untouched and both UIs share one source of truth.
 * - Uses the same dev port (1420) as the original UI so Tauri can attach to it.
 */
const here = path.dirname(fileURLToPath(import.meta.url))
const projectRoot = path.resolve(here, '..')
const host = process.env.TAURI_DEV_HOST

export default defineConfig({
  root: here,
  publicDir: path.resolve(projectRoot, 'public'),
  plugins: [react()],
  resolve: {
    alias: {
      '@shared': path.resolve(projectRoot, 'src'),
      '@v2': path.resolve(here, 'src'),
    },
  },
  css: {
    postcss: {
      plugins: [tailwindcss({ config: path.resolve(here, 'tailwind.config.js') }), autoprefixer()],
    },
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: 'ws', host, port: 1421 } : undefined,
    fs: { allow: [projectRoot] },
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },
  build: {
    outDir: path.resolve(projectRoot, 'dist-v2'),
    emptyOutDir: true,
    target: 'es2022',
    minify: 'esbuild',
    sourcemap: false,
  },
})
