import { defineConfig } from 'vitest/config'
import react from '@vitejs/plugin-react'
import { fileURLToPath, URL } from 'node:url'

// Separate config so the integration smoke flow runs via `pnpm test:e2e`
// without slowing down (or being pulled into) the fast `pnpm test` unit run.
export default defineConfig({
  plugins: [react()],
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('./src', import.meta.url)),
    },
  },
  test: {
    environment: 'jsdom',
    globals: true,
    include: ['e2e/**/*.test.{ts,tsx}'],
    setupFiles: ['e2e/setup.ts'],
    testTimeout: 20000,
    hookTimeout: 20000,
  },
})
