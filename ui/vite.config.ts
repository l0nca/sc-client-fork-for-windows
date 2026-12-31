import { defineConfig } from 'vite'
import { svelte } from '@sveltejs/vite-plugin-svelte'

export default defineConfig({
  plugins: [svelte()],
  server: { fs: { allow: ['..'] } },
  build: { target: 'edge109', assetsInlineLimit: 0 },
})
