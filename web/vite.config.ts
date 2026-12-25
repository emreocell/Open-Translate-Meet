import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vitest/config'

const server = process.env.OTM_SERVER ?? 'http://localhost:8080'

export default defineConfig({
  plugins: [svelte()],
  build: {
    target: 'baseline-widely-available',
    // From these versions on light-dark() is native. The rewrite for older ones resolves it on
    // :root, and the meeting would lose its dark colors.
    cssTarget: ['chrome123', 'edge123', 'firefox120', 'safari17.5'],
    assetsInlineLimit: 0,
  },
  server: {
    proxy: {
      '/api': { target: server, ws: true },
      '/mcp': { target: server },
    },
  },
  test: { include: ['src/**/*.test.ts'] },
})
