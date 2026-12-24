import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import { fileURLToPath, URL } from 'node:url'

const host = process.env.TAURI_DEV_HOST

export default defineConfig({
  plugins: [react()],
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('./src', import.meta.url)),
    },
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: 'ws', host, port: 1421 } : undefined,
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },
  build: {
    target: 'es2022',
    minify: 'esbuild',
    sourcemap: false,
    rollupOptions: {
      output: {
        manualChunks(id) {
          if (!id.includes('node_modules')) return undefined
          // Normalize Windows separators so the checks below stay portable.
          const path = id.replace(/\\/g, '/')
          // React runtime is needed on every screen — keep it in a stable,
          // cache-friendly vendor chunk.
          if (
            path.includes('/node_modules/react/') ||
            path.includes('/node_modules/react-dom/') ||
            path.includes('/node_modules/scheduler/') ||
            path.includes('/node_modules/use-sync-external-store/')
          ) {
            return 'react-vendor'
          }
          // recharts + its d3 dependencies are only reached through the lazily
          // loaded StatsPanel, so this chunk is fetched on demand.
          if (
            path.includes('/node_modules/recharts/') ||
            path.includes('/node_modules/d3-') ||
            path.includes('/node_modules/victory-vendor/') ||
            path.includes('/node_modules/internmap/') ||
            path.includes('/node_modules/decimal.js-light/')
          ) {
            return 'charts'
          }
          if (path.includes('/node_modules/framer-motion/')) return 'motion'
          if (path.includes('/node_modules/prism-react-renderer/')) return 'syntax'
          if (path.includes('/node_modules/pinyin-pro/')) return 'pinyin'
          if (path.includes('/node_modules/@radix-ui/')) return 'radix'
          return 'vendor'
        },
      },
    },
  },
})
